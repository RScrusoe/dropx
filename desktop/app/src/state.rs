//! App state and its one transition. IO is done here so views stay pure.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use dropx_core::{
    Config, Direction, Entry, HistoryEntry, Paths, ServerOptions, ServerState, ServerStatus,
    clipboard, fsops, history, net, qr, runtime, server,
};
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
    pub clipboard_in: Option<(PathBuf, String)>,
    pub clipboard_recent: Vec<(PathBuf, String)>,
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
            clipboard_in: None,
            clipboard_recent: Vec::new(),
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
            config: cfg,
            paths,
        };
        s.reload_entries();
        s.reload_history();
        s
    }

    /// Keeps the window title in step with the server without re-setting it every frame.
    pub fn sync_title(&mut self, tx: &mut Tx) {
        let title = if self.is_running() {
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
    /// typing stays cheap even over a big tree.
    fn sync_search(&mut self) {
        let needle = self.search.text.to_lowercase();
        if !self.search_all || needle.is_empty() {
            self.search_hits.clear();
            self.search_for = None;
            return;
        }
        if self.search_for.as_deref() == Some(needle.as_str()) {
            return;
        }
        self.search_hits = fsops::search(&self.config.folders, &needle, 500);
        self.search_for = Some(needle);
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

    fn reload_entries(&mut self) {
        match fsops::list_dir(&self.dir) {
            Ok(list) => {
                self.entries = list;
                self.folder_error = None;
            }
            Err(e) => {
                self.entries.clear();
                self.folder_error = Some(format!("Cannot read this folder: {e}"));
            }
        }
    }

    fn reload_history(&mut self) {
        // The log is the source of truth for network transfers; local sends were recorded already.
        if let Ok(log) = std::fs::read_to_string(self.paths.log_file()) {
            let _ = history::sync_from_log(&self.paths, &log);
        }
        self.history = history::load(&self.paths, 200).unwrap_or_default();
    }

    fn detect_incoming(&mut self) {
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
            return;
        }
        let arrived = !fresh.is_empty();
        for e in fresh {
            self.toast(format!("Received {}", e.name), Tone::Success);
        }
        if arrived {
            self.reload_history();
        }
    }

    fn start_server(&mut self) {
        let opts = ServerOptions {
            folders: self.config.folders.clone(),
            port: self.config.port,
            idle_minutes: self.config.idle_minutes,
            password: non_empty(&self.settings_password.text),
            extra: Vec::new(),
        };
        match server::start(&self.paths, &opts) {
            Ok(state) => {
                self.status = ServerStatus::Running(state);
                self.toast(format!("Sharing on {}", self.address()), Tone::Success);
            }
            Err(e) => {
                self.status = ServerStatus::Stopped;
                self.toast(format!("Server did not start: {e}"), Tone::Error);
            }
        }
    }

    fn stop_server(&mut self) {
        match server::stop(&self.paths, Some(self.config.port)) {
            Ok(true) => {
                self.status = ServerStatus::Stopped;
                self.toast("Server stopped", Tone::Info);
            }
            Ok(false) => {
                self.status = ServerStatus::Stopped;
                self.toast("Nothing was running", Tone::Info);
            }
            Err(e) => self.toast(format!("Could not stop: {e}"), Tone::Error),
        }
    }

    /// copyparty reads its volumes once at startup, so a folder change needs a restart.
    fn restart_if_sharing(&mut self, message: &str) {
        if self.is_running() {
            self.stop_server();
            self.start_server();
            self.toast(format!("{message} · server restarted"), Tone::Success);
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
                self.sync_search();
                if self.toast.as_ref().is_some_and(|t| t.until <= now) {
                    self.toast = None;
                }
                if self.is_running() {
                    if now - self.last_tick >= 1.0 {
                        self.last_tick = now;
                        let was_running = self.is_running();
                        self.status = server::status(&self.paths);
                        self.reload_entries();
                        self.detect_incoming();
                        if self.tab == Tab::Clipboard {
                            self.refresh_clip();
                        }
                        if was_running && !self.is_running() {
                            self.toast("Server stopped. Share again when you need it.", Tone::Info);
                        }
                    }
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
                self.restart_if_sharing("Folder shared");
            }
            Action::RemoveFolder(path) => {
                if self.config.folders.len() <= 1 {
                    self.toast("Keep at least one shared folder", Tone::Info);
                    return;
                }
                self.config.remove_folder(&path);
                let _ = self.config.save(&self.paths);
                if self.dir == path {
                    self.dir = self.config.primary_folder();
                    self.first_scan = true;
                    self.known.clear();
                    self.reload_entries();
                }
                self.restart_if_sharing("Folder removed");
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
            Action::StartServer => self.start_server(),
            Action::StopServer => self.stop_server(),
            Action::ToggleServer => {
                if self.is_running() {
                    self.stop_server();
                } else {
                    self.start_server();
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
                if !self.is_running() {
                    self.start_server();
                }
                if self.is_running() {
                    let _ = fsops::open_path(Path::new(&format!("http://{}", self.address())));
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
            Action::RefreshClip => self.refresh_clip(),
            Action::CopyFromPhone => {
                if let Some((_, text)) = self.clipboard_in.clone() {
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
                            self.stop_server();
                            self.start_server();
                        }
                        self.toast("Settings saved", Tone::Success);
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
    }

    fn refresh_clip(&mut self) {
        match clipboard::recent_texts_from_phone(&self.paths, 8) {
            Ok(found) => {
                self.clipboard_in = found.first().cloned();
                self.clipboard_recent = found;
            }
            Err(e) => self.toast(format!("Could not read the phone's text: {e}"), Tone::Error),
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

fn non_empty(text: &str) -> Option<String> {
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
