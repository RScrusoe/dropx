//! App state and its one transition. IO is done here so views stay pure.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use dropx_core::{
    Config, Direction, Entry, HistoryEntry, Paths, ServerOptions, ServerState, ServerStatus,
    clipboard, fsops, history, net, qr, runtime, server,
};
use rune::runtime::Waker;
use rune::{TextEdit, Tx};

use crate::theme::{Theme, human_time};

/// The most text the preview and the phone clipboard take at once.
pub const TEXT_LIMIT: u64 = 200 * 1024;

/// Which transfers the History tab shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HistoryFilter {
    #[default]
    All,
    In,
    Out,
}

impl HistoryFilter {
    pub fn title(self) -> &'static str {
        match self {
            HistoryFilter::All => "All",
            HistoryFilter::In => "Received",
            HistoryFilter::Out => "Sent",
        }
    }

    pub fn keeps(self, direction: dropx_core::Direction) -> bool {
        match self {
            HistoryFilter::All => true,
            HistoryFilter::In => direction == dropx_core::Direction::In,
            HistoryFilter::Out => direction == dropx_core::Direction::Out,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Files,
    History,
    Clipboard,
    Settings,
}

impl Tab {
    pub fn title(self) -> &'static str {
        match self {
            Tab::Files => "Files",
            Tab::History => "History",
            Tab::Clipboard => "Clipboard",
            Tab::Settings => "Settings",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Newest,
    Name,
    Size,
}

impl Sort {
    pub fn title(self) -> &'static str {
        match self {
            Sort::Newest => "Newest",
            Sort::Name => "Name",
            Sort::Size => "Largest",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Sort::Newest => Sort::Name,
            Sort::Name => Sort::Size,
            Sort::Size => Sort::Newest,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Info,
    Success,
    Error,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub message: String,
    pub tone: Tone,
    pub until: f64,
}

#[derive(Clone, Debug)]
pub enum Action {
    Tick(f64),
    SetTab(Tab),
    ToggleTheme,
    SwitchFolder(PathBuf),
    AddFolder(PathBuf),
    RemoveFolder(PathBuf),
    Navigate(PathBuf),
    Up,
    Refresh,
    Select(PathBuf),
    ToggleSelectMode,
    ToggleSearchAll,
    SelectAll,
    ClearSelection,
    CopySelected,
    SortNext,
    Open(PathBuf),
    Reveal(PathBuf),
    Trash(PathBuf),
    TrashSelected,
    SendPaths(Vec<PathBuf>),
    StartServer,
    StopServer,
    ToggleServer,
    CopyUrl,
    OpenWeb,
    OpenLog,
    ShowQr(bool),
    ShowKeys(bool),
    SendClipboard,
    CopyFromPhone,
    CopyClip(usize),
    CopyOutgoingClip(usize),
    OpenLink(String),
    RefreshClip,
    ClearHistory,
    OpenHistory(usize),
    RevealHistory(usize),
    SetHistoryFilter(HistoryFilter),
    OpenMenu(MenuTarget, f32, f32),
    CopyPath(PathBuf),
    Preview(PathBuf),
    ClosePreview,
    SendTextToPhone(PathBuf),
    SaveSettings,
    DownloadApk,
    DismissToast,
    Error(String),
}

/// What a right-click menu was opened on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuTarget {
    File(PathBuf),
    Folder(PathBuf),
    History(usize),
    Clipboard,
}

/// A text file shown in the preview sheet.
#[derive(Clone, Debug)]
pub struct Preview {
    pub name: String,
    pub path: PathBuf,
    pub text: String,
}

/// An open context menu: where it was opened and on what.
#[derive(Clone, Debug)]
pub struct Menu {
    pub x: f32,
    pub y: f32,
    pub target: MenuTarget,
}

/// A start/stop running off the UI thread; the result arrives on `rx`.
struct ServerJob {
    kind: ServerJobKind,
    rx: Receiver<ServerDone>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ServerJobKind {
    Start,
    Stop,
    Restart,
}

impl ServerJobKind {
    fn label(self) -> &'static str {
        match self {
            ServerJobKind::Start => "Starting…",
            ServerJobKind::Stop => "Stopping…",
            ServerJobKind::Restart => "Restarting…",
        }
    }

    /// Whether the server runs once this job is done.
    fn ends_running(self) -> bool {
        self != ServerJobKind::Stop
    }
}

/// What a background server job produced.
enum ServerDone {
    Started(dropx_core::Result<ServerState>),
    Stopped(dropx_core::Result<bool>),
    Restarted(dropx_core::Result<ServerState>, String),
}

pub struct State {
    pub paths: Paths,
    pub config: Config,
    pub theme: Theme,
    pub tab: Tab,
    pub status: ServerStatus,
    pub dir: PathBuf,
    pub entries: Vec<Entry>,
    pub folder_error: Option<String>,
    pub selected: HashSet<PathBuf>,
    pub select_mode: bool,
    pub search: TextEdit,
    pub search_all: bool,
    pub search_hits: Vec<Entry>,
    search_for: Option<String>,
    pub sort: Sort,
    pub history: Vec<HistoryEntry>,
    pub history_filter: HistoryFilter,
    pub history_search: TextEdit,
    pub clipboard_in: Option<(PathBuf, String)>,
    pub clipboard_recent: Vec<(PathBuf, String)>,
    pub clipboard_out_recent: Vec<(PathBuf, String)>,
    pub clipboard_out: TextEdit,
    pub toast: Option<Toast>,
    pub now: f64,
    pub title: String,
    pub last_tick: f64,
    pub show_qr: bool,
    pub show_keys: bool,
    pub menu: Option<Menu>,
    pub preview: Option<Preview>,
    pub settings_port: TextEdit,
    pub settings_idle: TextEdit,
    pub settings_password: TextEdit,
    known: HashSet<PathBuf>,
    first_scan: bool,
    /// The start/stop running off the UI thread, if one is.
    server_job: Option<ServerJob>,
    /// A restart asked for while a server job was in flight.
    restart_after: Option<String>,
    /// Opens the web UI once a start asked for by "Open" completes.
    open_after_start: bool,
    /// Wakes the event loop when a background job finishes.
    waker: Option<Waker>,
    /// Something the view shows changed since the last `poll` drained it.
    changed: bool,
    last_status: f64,
    history_log_pos: u64,
    last_clip: f64,
}

pub fn epoch_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl State {
    pub fn init() -> Self {
        Self::at(Paths::discover())
    }

    pub fn at(paths: Paths) -> Self {
        let _ = paths.ensure();
        let cfg = Config::load(&paths);
        let dir = cfg.primary_folder();
        let _ = std::fs::create_dir_all(&dir);
        let status = server::status(&paths);
        let mut s = Self {
            theme: Theme::new(cfg.dark),
            tab: Tab::Files,
            status,
            dir,
            entries: Vec::new(),
            folder_error: None,
            selected: HashSet::new(),
            select_mode: false,
            search: TextEdit::new(""),
            search_all: false,
            search_hits: Vec::new(),
            search_for: None,
            sort: Sort::Newest,
            history: Vec::new(),
            history_filter: HistoryFilter::All,
            history_search: TextEdit::new(""),
            clipboard_in: None,
            clipboard_recent: Vec::new(),
            clipboard_out_recent: Vec::new(),
            clipboard_out: TextEdit::new(""),
            toast: None,
            now: 0.0,
            title: String::new(),
            last_tick: 0.0,
            show_qr: false,
            show_keys: false,
            menu: None,
            preview: None,
            settings_port: TextEdit::new(cfg.port.to_string()),
            settings_idle: TextEdit::new(cfg.idle_minutes.to_string()),
            settings_password: TextEdit::new(""),
            known: HashSet::new(),
            first_scan: true,
            server_job: None,
            restart_after: None,
            open_after_start: false,
            waker: None,
            changed: false,
            last_status: 0.0,
            history_log_pos: 0,
            last_clip: 0.0,
            config: cfg,
            paths,
        };
        s.reload_entries();
        s.reload_history();
        s
    }

    /// Gives the state the event loop's waker, so a finished background job can
    /// wake `poll` to drain it. `AppSpec::setup`.
    pub fn setup(state: &mut State, waker: Waker) {
        state.waker = Some(waker);
    }

    /// Whether a start/stop is in flight, and the progress label for it.
    pub fn server_busy(&self) -> Option<&'static str> {
        self.server_job.as_ref().map(|job| job.kind.label())
    }

    /// Whether the last tick changed anything the view shows. `poll` drains it.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Keeps the window title in step with the server without re-setting it every frame.
    pub fn sync_title(&mut self, tx: &mut Tx) {
        let title = if let Some(job) = &self.server_job {
            format!("dropx · {}", job.kind.label())
        } else if self.is_running() {
            format!("dropx · {}", self.address())
        } else {
            "dropx".to_string()
        };
        if self.title != title {
            self.title = title;
            tx.set_title(&self.title);
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(self.status, ServerStatus::Running(_))
    }

    pub fn server_state(&self) -> Option<&ServerState> {
        match &self.status {
            ServerStatus::Running(state) => Some(state),
            ServerStatus::Stopped => None,
        }
    }

    pub fn address(&self) -> String {
        self.server_state().map_or_else(String::new, |st| {
            format!("{}:{}", net::lan_address(), st.port)
        })
    }

    pub fn idle_left(&self) -> Option<u64> {
        let st = self.server_state()?;
        if st.idle_minutes == 0 {
            return None;
        }
        let mut last = st.started;
        for e in &self.entries {
            last = last.max(e.modified);
        }
        if let Ok(meta) = std::fs::metadata(self.paths.log_file())
            && let Ok(modified) = meta.modified()
            && let Ok(since) = modified.duration_since(UNIX_EPOCH)
        {
            last = last.max(since.as_secs());
        }
        let limit = st.idle_minutes * 60;
        Some(limit.saturating_sub(epoch_now().saturating_sub(last)))
    }

    pub fn visible_entries(&self) -> Vec<&Entry> {
        let needle = self.search.text.to_lowercase();
        if self.search_all && !needle.is_empty() {
            return self.search_hits.iter().collect();
        }
        let mut list: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| needle.is_empty() || e.name.to_lowercase().contains(&needle))
            .collect();
        match self.sort {
            Sort::Newest => list.sort_by(|a, b| {
                b.modified
                    .cmp(&a.modified)
                    .then_with(|| a.name.cmp(&b.name))
            }),
            Sort::Name => list.sort_by_key(|e| e.name.to_lowercase()),
            Sort::Size => list.sort_by_key(|e| std::cmp::Reverse(e.bytes)),
        }
        list
    }

    /// Re-runs the all-folders search when its query changed. Bounded, so
    /// typing stays cheap even over a big tree. Returns whether the hits changed.
    fn sync_search(&mut self) -> bool {
        let needle = self.search.text.to_lowercase();
        if !self.search_all || needle.is_empty() {
            let had = !self.search_hits.is_empty() || self.search_for.is_some();
            self.search_hits.clear();
            self.search_for = None;
            return had;
        }
        if self.search_for.as_deref() == Some(needle.as_str()) {
            return false;
        }
        self.search_hits = fsops::search(&self.config.folders, &needle, 500);
        self.search_for = Some(needle);
        true
    }

    pub fn toast(&mut self, message: impl Into<String>, tone: Tone) {
        self.toast = Some(Toast {
            message: message.into(),
            tone,
            until: self.now + 5.0,
        });
    }

    /// Text files under 200 KB open in the preview sheet; anything else
    /// is handed to the system's own viewer.
    fn open_preview(&mut self, path: PathBuf) {
        let read = match std::fs::metadata(&path) {
            Ok(meta) if meta.len() > TEXT_LIMIT => {
                Err(format!("it is larger than {} KB", TEXT_LIMIT / 1024))
            }
            Ok(_) => match std::fs::read(&path) {
                Ok(bytes) if bytes.contains(&0) => Err("it is not text".to_string()),
                Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
                Err(e) => Err(e.to_string()),
            },
            Err(e) => Err(e.to_string()),
        };
        match read {
            Ok(text) => {
                let name = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |n| n.to_string_lossy().into_owned(),
                );
                self.preview = Some(Preview { name, path, text });
            }
            Err(why) => self.toast(format!("Cannot preview: {why}"), Tone::Info),
        }
    }

    /// Lists this folder only. Folder sizes are never shown, and walking every
    /// subtree here froze the window on large folders.
    fn reload_entries(&mut self) {
        self.reload_entries_with(fsops::list_dir_shallow);
    }

    /// The once-a-second tick only needs names, kinds and mtimes; the
    /// recursive folder sizes belong to user-triggered refreshes.
    fn reload_entries_quick(&mut self) -> bool {
        self.reload_entries_with(list_dir_for_tick)
    }

    /// True when the listing differs from what is shown, so an idle tick
    /// does not force a repaint.
    fn reload_entries_with(&mut self, list: fn(&Path) -> dropx_core::Result<Vec<Entry>>) -> bool {
        match list(&self.dir) {
            Ok(entries) => {
                let changed = !same_entries(&self.entries, &entries);
                self.entries = entries;
                self.folder_error = None;
                changed
            }
            Err(e) => {
                let changed = !self.entries.is_empty() || self.folder_error.is_none();
                self.entries.clear();
                self.folder_error = Some(format!("Cannot read this folder: {e}"));
                changed
            }
        }
    }

    fn reload_history(&mut self) {
        // The log is the source of truth for network transfers; local sends were
        // recorded already. Only the part since the last read is parsed: the log
        // grows all session and re-reading it on every arrival was quadratic.
        if let Ok(log) = std::fs::read_to_string(self.paths.log_file()) {
            let len = log.len() as u64;
            if len < self.history_log_pos {
                self.history_log_pos = 0; // the server truncates its log on start
            }
            if let Some(fresh) = log.get(self.history_log_pos as usize..) {
                let _ = history::sync_from_log(&self.paths, fresh);
                self.history_log_pos = len;
            }
        }
        self.history = history::load(&self.paths, 200).unwrap_or_default();
    }

    fn detect_incoming(&mut self) -> bool {
        let mut fresh = Vec::new();
        for e in &self.entries {
            if !self.known.contains(&e.path) {
                if !self.first_scan {
                    fresh.push(e.clone());
                }
                self.known.insert(e.path.clone());
            }
        }
        if self.first_scan {
            self.first_scan = false;
            return false;
        }
        let arrived = !fresh.is_empty();
        for e in fresh {
            self.toast(format!("Received {}", e.name), Tone::Success);
        }
        if arrived {
            self.reload_history();
        }
        arrived
    }

    fn server_options(&self) -> ServerOptions {
        ServerOptions {
            folders: self.config.folders.clone(),
            port: self.config.port,
            idle_minutes: self.config.idle_minutes,
            password: non_empty(&self.settings_password.text),
            extra: Vec::new(),
        }
    }

    /// Runs `work` on a thread and applies its result on a later tick, so a
    /// start or stop never freezes the window. Ignored while another job runs.
    fn begin_server_job(
        &mut self,
        kind: ServerJobKind,
        work: impl FnOnce() -> ServerDone + Send + 'static,
        tx: &mut Tx,
    ) {
        if self.server_busy().is_some() {
            return;
        }
        let (sender, rx) = mpsc::channel();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let done = work();
            let _ = sender.send(done);
            if let Some(waker) = waker {
                waker();
            }
        });
        self.server_job = Some(ServerJob { kind, rx });
        self.sync_title(tx);
    }

    fn start_server(&mut self, tx: &mut Tx) {
        if self.server_busy().is_some() {
            return;
        }
        let paths = self.paths.clone();
        let opts = self.server_options();
        self.begin_server_job(
            ServerJobKind::Start,
            move || ServerDone::Started(server::start(&paths, &opts)),
            tx,
        );
    }

    fn stop_server(&mut self, tx: &mut Tx) {
        if self.server_busy().is_some() {
            return;
        }
        self.restart_after = None;
        let paths = self.paths.clone();
        let port = self.config.port;
        self.begin_server_job(
            ServerJobKind::Stop,
            move || ServerDone::Stopped(server::stop(&paths, Some(port))),
            tx,
        );
    }

    fn restart_server(&mut self, message: &str, tx: &mut Tx) {
        if let Some(job) = &self.server_job {
            if job.kind.ends_running() {
                self.restart_after = Some(message.to_string());
            } else {
                self.toast(message, Tone::Info);
            }
            return;
        }
        let paths = self.paths.clone();
        let opts = self.server_options();
        let port = self.config.port;
        let message = message.to_string();
        self.begin_server_job(
            ServerJobKind::Restart,
            move || {
                let _ = server::stop(&paths, Some(port));
                ServerDone::Restarted(server::start(&paths, &opts), message)
            },
            tx,
        );
    }

    /// Applies a finished background job; true when there was one to apply.
    fn drain_server_job(&mut self) -> bool {
        let Some(job) = &self.server_job else {
            return false;
        };
        match job.rx.try_recv() {
            Ok(done) => {
                self.server_job = None;
                self.finish_server_job(done);
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.server_job = None;
                self.toast("The server task ended unexpectedly", Tone::Error);
                true
            }
        }
    }

    fn finish_server_job(&mut self, done: ServerDone) {
        match done {
            ServerDone::Started(Ok(state)) => {
                self.status = ServerStatus::Running(state);
                self.toast(format!("Sharing on {}", self.address()), Tone::Success);
                if std::mem::take(&mut self.open_after_start) {
                    let _ = fsops::open_path(Path::new(&format!("http://{}", self.address())));
                }
            }
            ServerDone::Started(Err(e)) => {
                self.status = ServerStatus::Stopped;
                self.open_after_start = false;
                self.toast(format!("Server did not start: {e}"), Tone::Error);
            }
            ServerDone::Stopped(Ok(true)) => {
                self.status = ServerStatus::Stopped;
                self.toast("Server stopped", Tone::Info);
            }
            ServerDone::Stopped(Ok(false)) => {
                self.status = ServerStatus::Stopped;
                self.toast("Nothing was running", Tone::Info);
            }
            ServerDone::Stopped(Err(e)) => self.toast(format!("Could not stop: {e}"), Tone::Error),
            ServerDone::Restarted(Ok(state), message) => {
                self.status = ServerStatus::Running(state);
                self.toast(format!("{message} · server restarted"), Tone::Success);
            }
            ServerDone::Restarted(Err(e), _) => {
                self.status = ServerStatus::Stopped;
                self.toast(format!("Server did not start: {e}"), Tone::Error);
            }
        }
    }

    /// copyparty reads its volumes once at startup, so a folder change needs a restart.
    fn restart_if_sharing(&mut self, message: &str, tx: &mut Tx) {
        if self.is_running() {
            self.restart_server(message, tx);
        } else {
            self.toast(message, Tone::Info);
        }
    }

    fn send(&mut self, sources: Vec<PathBuf>) {
        if sources.is_empty() {
            return;
        }
        let dest = self.config.primary_folder();
        let mut sent = 0;
        for src in sources {
            match fsops::copy_into(&src, &dest) {
                Ok(path) => {
                    let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
                    let entry = HistoryEntry {
                        name: path.file_name().map_or_else(
                            || path.display().to_string(),
                            |n| n.to_string_lossy().into_owned(),
                        ),
                        path: path.clone(),
                        bytes,
                        direction: Direction::Out,
                        at: epoch_now(),
                    };
                    let _ = history::record(&self.paths, &entry);
                    self.known.insert(path);
                    sent += 1;
                }
                Err(e) => self.toast(
                    format!("Could not send {}: {e}", src.display()),
                    Tone::Error,
                ),
            }
        }
        if sent > 0 {
            self.toast(
                format!("Sent {sent} item{}", if sent == 1 { "" } else { "s" }),
                Tone::Success,
            );
            self.reload_entries();
            self.reload_history();
        }
    }

    fn remove(&mut self, path: PathBuf) {
        match fsops::trash(&path) {
            Ok(()) => {
                self.selected.remove(&path);
                self.known.remove(&path);
                self.reload_entries();
                self.toast("Moved to Trash", Tone::Info);
            }
            Err(e) => self.toast(format!("Could not remove: {e}"), Tone::Error),
        }
    }

    pub fn apply(&mut self, action: Action, tx: &mut Tx) {
        match action {
            Action::Tick(now) => {
                self.now = now;
                if self.sync_search() {
                    self.changed = true;
                }
                if self.toast.as_ref().is_some_and(|t| t.until <= now) {
                    self.toast = None;
                    self.changed = true;
                }
                if self.drain_server_job() {
                    self.changed = true;
                }
                if self.server_job.is_none()
                    && let Some(message) = self.restart_after.take()
                {
                    self.restart_server(&message, tx);
                }
                if self.is_running() && now - self.last_tick >= 1.0 {
                    self.last_tick = now;
                    let was_running = self.is_running();
                    // The supervisor owns idle shutdown; the window only needs
                    // to notice it, so a cheap check every few seconds is enough.
                    if now - self.last_status >= 5.0 {
                        self.last_status = now;
                        self.status = server::status(&self.paths);
                    }
                    let mut changed = self.reload_entries_quick();
                    changed |= self.detect_incoming();
                    if self.tab == Tab::Clipboard && now - self.last_clip >= 5.0 {
                        self.last_clip = now;
                        changed |= self.refresh_clip();
                    }
                    if was_running && !self.is_running() {
                        self.toast("Server stopped. Share again when you need it.", Tone::Info);
                        changed = true;
                    }
                    if changed {
                        self.changed = true;
                    }
                }
                if self.is_running() {
                    tx.wake_after(Duration::from_millis(700));
                }
            }
            Action::SetTab(tab) => {
                self.tab = tab;
                if tab == Tab::History {
                    self.reload_history();
                }
                if tab == Tab::Clipboard {
                    self.refresh_clip();
                }
            }
            Action::ToggleTheme => {
                self.config.dark = !self.config.dark;
                self.theme = Theme::new(self.config.dark);
                let _ = self.config.save(&self.paths);
            }
            Action::SwitchFolder(path) => {
                self.dir = path;
                self.selected.clear();
                self.first_scan = true;
                self.known.clear();
                self.reload_entries();
            }
            Action::AddFolder(path) => {
                self.config.add_folder(&path);
                let _ = self.config.save(&self.paths);
                self.dir = path;
                self.first_scan = true;
                self.known.clear();
                self.reload_entries();
                self.restart_if_sharing("Folder shared", tx);
            }
            Action::RemoveFolder(path) => {
                if self.config.folders.len() <= 1 {
                    self.toast("Keep at least one shared folder", Tone::Info);
                } else {
                    self.config.remove_folder(&path);
                    let _ = self.config.save(&self.paths);
                    if self.dir == path {
                        self.dir = self.config.primary_folder();
                        self.first_scan = true;
                        self.known.clear();
                        self.reload_entries();
                    }
                    self.restart_if_sharing("Folder removed", tx);
                }
            }
            Action::Navigate(path) => {
                self.search_all = false;
                self.search_hits.clear();
                self.search_for = None;
                self.dir = path;
                self.selected.clear();
                self.first_scan = true;
                self.known.clear();
                self.reload_entries();
            }
            Action::Up => {
                if let Some(parent) = self.dir.parent().map(Path::to_path_buf) {
                    self.dir = parent;
                    self.selected.clear();
                    self.first_scan = true;
                    self.known.clear();
                    self.reload_entries();
                }
            }
            Action::Refresh => {
                self.status = server::status(&self.paths);
                self.reload_entries();
                self.reload_history();
                self.search_for = None;
                self.sync_search();
                self.toast("Refreshed", Tone::Info);
            }
            Action::Select(path) => {
                if !self.selected.remove(&path) {
                    self.selected.insert(path);
                }
            }
            Action::ToggleSelectMode => {
                self.select_mode = !self.select_mode;
                if !self.select_mode {
                    self.selected.clear();
                }
            }
            Action::SelectAll => {
                for e in &self.entries {
                    self.selected.insert(e.path.clone());
                }
            }
            Action::ClearSelection => self.selected.clear(),
            Action::CopySelected => {
                if self.selected.is_empty() {
                    self.toast("Nothing selected", Tone::Info);
                } else {
                    let mut paths: Vec<String> = self
                        .selected
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect();
                    paths.sort();
                    tx.copy(paths.join("\n"));
                    self.toast("Paths copied", Tone::Success);
                }
            }
            Action::SortNext => self.sort = self.sort.next(),
            Action::Open(path) => {
                if let Err(e) = fsops::open_path(&path) {
                    self.toast(format!("Could not open: {e}"), Tone::Error);
                }
            }
            Action::Reveal(path) => {
                if let Err(e) = fsops::reveal(&path) {
                    self.toast(format!("Could not reveal: {e}"), Tone::Error);
                }
            }
            Action::Trash(path) => self.remove(path),
            Action::TrashSelected => {
                let paths: Vec<PathBuf> = self.selected.iter().cloned().collect();
                for path in paths {
                    self.remove(path);
                }
            }
            Action::SendPaths(paths) => self.send(paths),
            Action::StartServer => self.start_server(tx),
            Action::StopServer => self.stop_server(tx),
            Action::ToggleServer => {
                if self.server_busy().is_none() {
                    if self.is_running() {
                        self.stop_server(tx);
                    } else {
                        self.start_server(tx);
                    }
                }
            }
            Action::SetHistoryFilter(filter) => self.history_filter = filter,
            Action::ToggleSearchAll => {
                self.search_all = !self.search_all;
                self.search_for = None;
                self.sync_search();
            }
            Action::OpenMenu(target, x, y) => {
                self.menu = Some(Menu { x, y, target });
            }
            Action::Preview(path) => self.open_preview(path),
            Action::ClosePreview => self.preview = None,
            Action::SendTextToPhone(path) => match std::fs::read(&path) {
                Ok(bytes) if bytes.len() as u64 <= TEXT_LIMIT => {
                    let text = String::from_utf8_lossy(&bytes);
                    match clipboard::send_clipboard(&self.paths, &text) {
                        Ok(_) => self.toast("Text is on the phone clipboard", Tone::Success),
                        Err(e) => self.toast(format!("Could not send: {e}"), Tone::Error),
                    }
                }
                Ok(_) => self.toast(
                    format!(
                        "Only files under {} KB can be sent as text",
                        TEXT_LIMIT / 1024
                    ),
                    Tone::Info,
                ),
                Err(e) => self.toast(format!("Could not read: {e}"), Tone::Error),
            },
            Action::CopyPath(path) => {
                tx.copy(path.display().to_string());
                self.toast("Path copied", Tone::Success);
            }
            Action::CopyUrl => {
                let url = format!("http://{}", self.address());
                tx.copy(url);
                self.toast("Address copied", Tone::Success);
            }
            Action::OpenWeb => {
                if self.is_running() {
                    let _ = fsops::open_path(Path::new(&format!("http://{}", self.address())));
                } else if self.server_busy().is_none() {
                    self.open_after_start = true;
                    self.start_server(tx);
                }
            }
            Action::OpenLog => {
                let path = self.paths.log_file();
                if let Err(e) = fsops::open_path(&path) {
                    self.toast(format!("No log to open: {e}"), Tone::Error);
                }
            }
            Action::ShowQr(show) => self.show_qr = show,
            Action::ShowKeys(show) => self.show_keys = show,
            Action::SendClipboard => {
                let text = self.clipboard_out.text.clone();
                if text.trim().is_empty() {
                    self.toast("Nothing to send", Tone::Info);
                } else {
                    match clipboard::send_clipboard(&self.paths, &text) {
                        Ok(_) => {
                            self.clipboard_out = TextEdit::new("");
                            self.toast("Copied on your phone", Tone::Success);
                        }
                        Err(e) => self.toast(format!("Could not send: {e}"), Tone::Error),
                    }
                }
            }
            Action::RefreshClip => {
                self.refresh_clip();
            }
            Action::CopyFromPhone => {
                if let Some((_, text)) = self.clipboard_in.clone() {
                    tx.copy(text);
                    self.toast("Copied to the Mac clipboard", Tone::Success);
                }
            }
            Action::CopyOutgoingClip(i) => {
                if let Some((_, text)) = self.clipboard_out_recent.get(i).cloned() {
                    tx.copy(text);
                    self.toast("Copied to the Mac clipboard", Tone::Success);
                }
            }
            Action::CopyClip(i) => {
                if let Some((_, text)) = self.clipboard_recent.get(i).cloned() {
                    tx.copy(text);
                    self.toast("Copied to the Mac clipboard", Tone::Success);
                }
            }
            Action::OpenLink(link) => {
                if let Err(e) = tx.open_url(&link) {
                    self.toast(format!("Could not open link: {e}"), Tone::Error);
                }
            }
            Action::ClearHistory => match history::clear(&self.paths) {
                Ok(()) => {
                    self.history.clear();
                    self.toast("History cleared", Tone::Info);
                }
                Err(e) => self.toast(format!("Could not clear: {e}"), Tone::Error),
            },
            Action::OpenHistory(i) => {
                if let Some(path) = self.history.get(i).map(|e| e.path.clone()) {
                    if path.is_dir() {
                        self.apply(Action::Navigate(path), tx);
                    } else if let Err(err) = fsops::open_path(&path) {
                        self.toast(format!("Could not open: {err}"), Tone::Error);
                    }
                }
            }
            Action::RevealHistory(i) => {
                if let Some(e) = self.history.get(i)
                    && let Err(err) = fsops::reveal(&e.path)
                {
                    self.toast(format!("Could not reveal: {err}"), Tone::Error);
                }
            }
            Action::SaveSettings => {
                let port: u16 = self
                    .settings_port
                    .text
                    .trim()
                    .parse()
                    .unwrap_or(self.config.port);
                let idle: u64 = self
                    .settings_idle
                    .text
                    .trim()
                    .parse()
                    .unwrap_or(self.config.idle_minutes);
                let restart = self.is_running()
                    && (port != self.config.port || idle != self.config.idle_minutes);
                self.config.port = port;
                self.config.idle_minutes = idle;
                match self.config.save(&self.paths) {
                    Ok(()) => {
                        if restart {
                            self.restart_server("Settings saved", tx);
                        } else {
                            self.toast("Settings saved", Tone::Success);
                        }
                    }
                    Err(e) => self.toast(format!("Could not save: {e}"), Tone::Error),
                }
            }
            Action::DownloadApk => match runtime::apk_file(&self.paths) {
                Ok(path) => {
                    if let Err(e) = fsops::reveal(&path) {
                        self.toast(format!("APK at {}: {e}", path.display()), Tone::Error);
                    } else {
                        self.toast(format!("APK: {}", path.display()), Tone::Info);
                    }
                }
                Err(e) => self.toast(format!("Could not write the APK: {e}"), Tone::Error),
            },
            Action::DismissToast => self.toast = None,
            Action::Error(e) => self.toast(e, Tone::Error),
        }
        // Handlers don't get a poll of their own: arm the wake that lets a toast
        // expire and a background job report back even if nothing else moves.
        if let Some(toast) = &self.toast {
            tx.wake_after(Duration::from_secs_f64((toast.until - self.now).max(0.05)));
        }
        if self.server_job.is_some() {
            tx.wake_after(Duration::from_millis(100));
        }
        // Typing in the all-folders search refreshes its hits on the next tick.
        if self.search_pending() {
            tx.wake_after(Duration::ZERO);
        }
    }

    /// Whether the all-folders search has a query its hits don't answer yet.
    fn search_pending(&self) -> bool {
        if !self.search_all || self.search.text.is_empty() {
            return false;
        }
        let needle = self.search.text.to_lowercase();
        self.search_for.as_deref() != Some(needle.as_str())
    }

    fn refresh_clip(&mut self) -> bool {
        self.clipboard_out_recent = clipboard::outgoing_texts(&self.paths, 8).unwrap_or_default();
        match clipboard::recent_texts_from_phone(&self.paths, 8) {
            Ok(found) => {
                let changed = found.len() != self.clipboard_recent.len()
                    || found
                        .iter()
                        .zip(&self.clipboard_recent)
                        .any(|(a, b)| a.0 != b.0 || a.1 != b.1);
                self.clipboard_in = found.first().cloned();
                self.clipboard_recent = found;
                changed
            }
            Err(e) => {
                self.toast(format!("Could not read the phone's text: {e}"), Tone::Error);
                true
            }
        }
    }

    pub fn qr_rows(&self) -> Vec<Vec<bool>> {
        qr::Qr::encode(&format!("http://{}/", self.address()))
            .map_or_else(|_| Vec::new(), |q| q.rows())
    }

    pub fn history_label(&self, entry: &HistoryEntry) -> String {
        let verb = match entry.direction {
            Direction::In => "from phone",
            Direction::Out => "to phone",
        };
        let time = human_time(entry.at, epoch_now());
        let base = if entry.bytes == 0 {
            verb.to_string()
        } else {
            format!("{} · {}", fsops::human_size(entry.bytes), verb)
        };
        if time.is_empty() {
            base
        } else {
            format!("{base} · {time}")
        }
    }
}

/// Field-by-field so an unchanged listing is one cheap pass, not a repaint.
fn same_entries(a: &[Entry], b: &[Entry]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.name == y.name
                && x.path == y.path
                && x.is_dir == y.is_dir
                && x.bytes == y.bytes
                && x.modified == y.modified
        })
}

fn non_empty(text: &str) -> Option<String> {
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// What the once-a-second reload lists. Recursive folder sizes are the costly
/// part of `list_dir`, so the periodic path only lists this folder's entries.
fn list_dir_for_tick(dir: &Path) -> dropx_core::Result<Vec<Entry>> {
    fsops::list_dir_shallow(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let dir = std::env::temp_dir()
                .join(format!("dropx-state-{name}-{}-{nanos}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn state(name: &str) -> (State, Temp) {
        let temp = Temp::new(name);
        let paths = Paths {
            home: temp.0.join("home"),
        };
        paths.ensure().unwrap();
        let shared = temp.0.join("shared");
        std::fs::create_dir_all(&shared).unwrap();
        Config {
            folders: vec![shared],
            ..Config::default()
        }
        .save(&paths)
        .unwrap();
        (State::at(paths), temp)
    }

    #[test]
    fn sort_cycles_through_its_three_orders() {
        assert_eq!(Sort::Newest.next(), Sort::Name);
        assert_eq!(Sort::Name.next(), Sort::Size);
        assert_eq!(Sort::Size.next(), Sort::Newest);
    }

    #[test]
    fn history_filters_keep_their_own_direction() {
        use dropx_core::Direction;
        assert!(HistoryFilter::All.keeps(Direction::In));
        assert!(HistoryFilter::All.keeps(Direction::Out));
        assert!(HistoryFilter::In.keeps(Direction::In));
        assert!(!HistoryFilter::In.keeps(Direction::Out));
        assert!(HistoryFilter::Out.keeps(Direction::Out));
        assert!(!HistoryFilter::Out.keeps(Direction::In));
    }

    #[test]
    fn an_empty_password_setting_means_no_password() {
        assert_eq!(non_empty("   "), None);
        assert_eq!(non_empty(" s3cret "), Some("s3cret".into()));
    }

    #[test]
    fn a_quiet_tick_asks_for_no_repaint() {
        let (mut s, _temp) = state("quiet");
        let mut tx = Tx::default();
        s.apply(Action::Tick(1.0), &mut tx);
        assert!(
            !s.take_changed(),
            "nothing moved, so no repaint is asked for"
        );
    }

    #[test]
    fn a_toast_asks_for_a_repaint_only_when_it_expires() {
        let (mut s, _temp) = state("toast");
        s.now = 0.0;
        s.toast("Saved", Tone::Info);
        let mut tx = Tx::default();
        s.apply(Action::Tick(1.0), &mut tx);
        assert!(!s.take_changed(), "the toast is still up");
        s.apply(Action::Tick(6.0), &mut tx);
        assert!(s.toast.is_none());
        assert!(s.take_changed(), "the toast went away");
    }

    #[test]
    fn a_second_server_job_is_ignored_while_one_runs() {
        let (mut s, _temp) = state("busy");
        let mut tx = Tx::default();
        let (release, wait) = mpsc::channel::<()>();
        s.begin_server_job(
            ServerJobKind::Start,
            move || {
                let _ = wait.recv();
                ServerDone::Stopped(Ok(false))
            },
            &mut tx,
        );
        s.begin_server_job(
            ServerJobKind::Stop,
            || ServerDone::Stopped(Ok(false)),
            &mut tx,
        );
        assert_eq!(
            s.server_busy(),
            Some("Starting…"),
            "the first job still owns the server"
        );
        release.send(()).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while s.server_busy().is_some() && std::time::Instant::now() < deadline {
            s.apply(Action::Tick(10.0), &mut tx);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            s.server_busy().is_none(),
            "the job finished and was drained"
        );
    }

    #[test]
    fn a_finished_job_is_applied_on_the_next_tick() {
        let (mut s, _temp) = state("done");
        let mut tx = Tx::default();
        let (sender, rx) = mpsc::channel();
        s.server_job = Some(ServerJob {
            kind: ServerJobKind::Stop,
            rx,
        });
        sender.send(ServerDone::Stopped(Ok(true))).unwrap();
        s.apply(Action::Tick(1.0), &mut tx);
        assert!(s.server_busy().is_none());
        assert_eq!(s.status, ServerStatus::Stopped);
        let toast = s.toast.as_ref().expect("the stop is reported");
        assert_eq!(toast.message, "Server stopped");
        assert!(s.take_changed(), "the result repaints the window");
    }

    #[test]
    fn every_reload_is_shallow_so_big_trees_stay_fast() {
        let (mut s, _temp) = state("sizes");
        let sub = s.dir.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("a.bin"), [0u8; 64]).unwrap();
        s.reload_entries();
        let size_of = |s: &State, name: &str| {
            s.entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap()
                .bytes
        };
        assert_eq!(size_of(&s, "sub"), 0, "no subtree is walked, on any reload");

        std::fs::write(sub.join("b.bin"), [0u8; 10]).unwrap();
        std::fs::write(s.dir.join("new.txt"), "hi").unwrap();
        s.reload_entries_quick();
        assert_eq!(size_of(&s, "sub"), 0);
        assert_eq!(size_of(&s, "new.txt"), 2, "new files still show up");
    }
}
