//! Starting, supervising and stopping the bundled copyparty server.
//!
//! `start` runs this binary again in a hidden `_serve` mode:
//!
//! ```text
//! dropx _serve --port PORT --idle MINUTES [--owner PID] --folder FOLDER [--folder ...] [-- EXTRA...]
//! ```
//!
//! with the password in `DROPX_PASSWORD`. The app's entry point dispatches
//! `_serve` to [`serve_foreground`] after parsing those arguments. `--owner`
//! names the process that asked for the server (the GUI app); when it exits,
//! the supervisor stops copyparty and itself.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::config::{Config, Paths, home_dir};
use crate::net;
use crate::runtime;
use crate::{Error, Result, strip_ansi};

const START_TIMEOUT: Duration = Duration::from_secs(30);
const STOP_TIMEOUT: Duration = Duration::from_secs(10);
const IDLE_PROBE: Duration = Duration::from_secs(5);
/// Bytes between two probes that count as a slow upload rather than polling.
const ACTIVITY_BYTES: u64 = 100_000;

/// What the running supervisor reported about itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerState {
    pub pid: u32,
    pub port: u16,
    pub folders: Vec<PathBuf>,
    pub idle_minutes: u64,
    pub password: bool,
    pub started: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerStatus {
    Running(ServerState),
    Stopped,
}

#[derive(Clone, Debug, Default)]
pub struct ServerOptions {
    pub folders: Vec<PathBuf>,
    pub port: u16,
    pub idle_minutes: u64,
    pub password: Option<String>,
    pub extra: Vec<String>,
}

/// The address to type into the phone: `192.168.0.7:3923`.
pub fn address(state: &ServerState) -> String {
    format!("{}:{}", net::lan_address(), state.port)
}

/// Running only when the recorded pid is alive and still our supervisor; a
/// reused process id does not count.
pub fn status(paths: &Paths) -> ServerStatus {
    match read_state(paths) {
        Some(state) if is_supervisor(state.pid) => ServerStatus::Running(state),
        _ => ServerStatus::Stopped,
    }
}

fn read_state(paths: &Paths) -> Option<ServerState> {
    let text = fs::read_to_string(paths.state_file()).ok()?;
    serde_json::from_str(&text).ok()
}

fn is_supervisor(pid: u32) -> bool {
    pid != 0 && command_of(pid).is_some_and(|command| command.contains("_serve"))
}

fn command_of(pid: u32) -> Option<String> {
    let output = Command::new("ps")
        .args(["-o", "command=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// The owner counts as alive only while a dropx process still has its pid:
/// after the app exits the pid can be reused by something else.
fn owner_alive(pid: u32) -> bool {
    command_of(pid).is_some_and(|command| command.contains("dropx"))
}

/// Starts the detached supervisor owned by this process and waits until the
/// port accepts connections. The supervisor stops when this process exits, so
/// a GUI app that is closed or crashes leaves nothing behind.
pub fn start(paths: &Paths, opts: &ServerOptions) -> Result<ServerState> {
    start_with_owner(paths, opts, Some(std::process::id()))
}

/// Starts the detached supervisor without an owner: it keeps running until
/// stopped, like `dropx start` from a terminal.
pub fn start_unowned(paths: &Paths, opts: &ServerOptions) -> Result<ServerState> {
    start_with_owner(paths, opts, None)
}

fn start_with_owner(
    paths: &Paths,
    opts: &ServerOptions,
    owner: Option<u32>,
) -> Result<ServerState> {
    paths.ensure()?;
    let config = Config::load(paths);
    let folders = if opts.folders.is_empty() {
        vec![config.primary_folder()]
    } else {
        opts.folders.clone()
    };
    for folder in &folders {
        if folder.exists() && !folder.is_dir() {
            return Err(Error::Msg(format!("not a folder: {}", folder.display())));
        }
        fs::create_dir_all(folder)?;
    }
    let port = if opts.port == 0 {
        config.port
    } else {
        opts.port
    };
    stop(paths, Some(port))?;
    if net::listening(port) {
        return Err(Error::Msg(format!(
            "port {port} is used by another program. Try port {}.",
            port.saturating_add(1)
        )));
    }

    let mut command = Command::new(std::env::current_exe()?);
    command
        .arg("_serve")
        .arg("--port")
        .arg(port.to_string())
        .arg("--idle")
        .arg(opts.idle_minutes.to_string());
    if let Some(owner) = owner {
        command.arg("--owner").arg(owner.to_string());
    }
    for folder in &folders {
        command.arg("--folder").arg(folder);
    }
    if !opts.extra.is_empty() {
        command.arg("--").args(&opts.extra);
    }
    match &opts.password {
        Some(password) => command.env("DROPX_PASSWORD", password),
        None => command.env_remove("DROPX_PASSWORD"),
    };
    let log = fs::File::create(paths.log_file())?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn()?;

    let deadline = Instant::now() + START_TIMEOUT;
    loop {
        if net::listening(port) {
            break;
        }
        if let Some(exit) = child.try_wait()? {
            return Err(Error::Msg(format!(
                "the server did not start ({exit}). Last lines of {}:\n{}",
                paths.log_file().display(),
                recent_log(paths, 15)
            )));
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stop(paths, Some(port));
            return Err(Error::Msg(format!(
                "the server did not start within {}s. Last lines of {}:\n{}",
                START_TIMEOUT.as_secs(),
                paths.log_file().display(),
                recent_log(paths, 15)
            )));
        }
        thread::sleep(Duration::from_millis(300));
    }

    let state = wait_for_state(paths).unwrap_or_else(|| ServerState {
        pid: child.id(),
        port,
        folders: folders.clone(),
        idle_minutes: opts.idle_minutes,
        password: opts.password.is_some(),
        started: now_secs(),
    });
    // Reap the supervisor when it exits, so a long-lived UI leaves no zombie.
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(state)
}

fn wait_for_state(paths: &Paths) -> Option<ServerState> {
    for _ in 0..20 {
        if let Some(state) = read_state(paths) {
            return Some(state);
        }
        thread::sleep(Duration::from_millis(100));
    }
    None
}

/// Stops the supervisor and any copyparty still listening on the port(s),
/// waiting up to ten seconds. Returns whether anything was stopped.
pub fn stop(paths: &Paths, port: Option<u16>) -> Result<bool> {
    let state = read_state(paths);
    let mut ports: Vec<u16> = Vec::new();
    if let Some(port) = port {
        ports.push(port);
    }
    if let Some(state) = &state {
        ports.push(state.port);
    }
    if ports.is_empty() {
        ports.push(Config::load(paths).port);
    }
    ports.sort_unstable();
    ports.dedup();

    let mut stopped = false;
    let supervisor = state.as_ref().filter(|state| is_supervisor(state.pid));
    if let Some(state) = supervisor {
        terminate(state.pid);
        stopped = true;
    }
    let mut groups: Vec<u32> = Vec::new();
    for port in &ports {
        for pid in pids_listening(*port) {
            if command_of(pid).is_some_and(|command| command.contains("copyparty")) {
                signal_group("-TERM", pid);
                groups.push(pid);
                stopped = true;
            }
        }
    }
    if stopped {
        let deadline = Instant::now() + STOP_TIMEOUT;
        while Instant::now() < deadline
            && (ports.iter().any(|port| net::listening(*port))
                || matches!(status(paths), ServerStatus::Running(_)))
        {
            thread::sleep(Duration::from_millis(200));
        }
    }
    // A server that ignored SIGTERM must not survive as an orphan.
    for pid in groups {
        if group_alive(pid) {
            signal_group("-KILL", pid);
        }
    }
    remove_state(paths)?;
    Ok(stopped)
}

fn remove_state(paths: &Paths) -> Result<()> {
    match fs::remove_file(paths.state_file()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Stops copyparty's whole process group, escalating to SIGKILL if it is
/// still there after a few seconds. A child that ignores SIGTERM (or one of
/// its own children holding the output pipe) must not keep the supervisor
/// alive after the app is gone.
fn stop_child(pid: u32) {
    signal_group("-TERM", pid);
    thread::spawn(move || {
        for _ in 0..50 {
            thread::sleep(Duration::from_millis(100));
            if !group_alive(pid) {
                return;
            }
        }
        signal_group("-KILL", pid);
    });
}

fn signal_group(signal: &str, pgid: u32) {
    let _ = Command::new("kill")
        .arg(signal)
        .arg("--")
        .arg(format!("-{pgid}"))
        .status();
}

fn group_alive(pgid: u32) -> bool {
    Command::new("kill")
        .arg("-0")
        .arg("--")
        .arg(format!("-{pgid}"))
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn terminate(pid: u32) {
    let _ = Command::new("kill")
        .arg("-TERM")
        .arg(pid.to_string())
        .status();
}

fn pids_listening(port: u16) -> Vec<u32> {
    let Ok(output) = Command::new("lsof")
        .args(["-t", "-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN"])
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .filter_map(|text| text.parse().ok())
        .collect()
}

/// Asks the running supervisor to stop; it reacts within a second or two.
pub fn request_stop(paths: &Paths) -> Result<()> {
    let ctl = paths.ctl_dir();
    fs::create_dir_all(&ctl)?;
    fs::write(ctl.join("stop"), format!("{}\n", now_secs()))?;
    Ok(())
}

/// The last `lines` lines of the server log, or empty when there is none.
pub fn recent_log(paths: &Paths, lines: usize) -> String {
    let Ok(bytes) = fs::read(paths.log_file()) else {
        return String::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// Builds copyparty's arguments after the interpreter (`python3`):
/// `-u <script> -p PORT -v ... --hist ... -e2dsa -z --name dropx [-a me:PW] [extra...]`.
///
/// Mounts: a single shared folder is the web root (`/`). With several, each
/// one is a top-level folder named after it, deduped as `name-2`, `name-3`,
/// ... so the phone always sees a readable tree. The info and control
/// folders stay `/.dropx` and `/.dropx-ctl`, and copyparty's own database and
/// history live in `<home>/hist`, never inside a shared folder.
pub fn copyparty_args(
    script: &Path,
    paths: &Paths,
    folders: &[PathBuf],
    port: u16,
    password: Option<&str>,
    extra: &[String],
) -> Vec<String> {
    let access = if password.is_some() { ",me" } else { "" };
    let mut args: Vec<String> = vec![
        "-u".to_string(),
        script.display().to_string(),
        "-p".to_string(),
        port.to_string(),
    ];
    for (folder, mount) in folders.iter().zip(mount_names(folders)) {
        let spec = if mount.is_empty() {
            format!("{}::rw{}", folder.display(), access)
        } else {
            format!("{}:{}:rw{}", folder.display(), mount, access)
        };
        args.push("-v".to_string());
        args.push(spec);
    }
    args.push("-v".to_string());
    args.push(format!("{}:.dropx:r{}", paths.info_dir().display(), access));
    args.push("-v".to_string());
    args.push(format!(
        "{}:.dropx-ctl:w{}",
        paths.ctl_dir().display(),
        access
    ));
    args.push("--hist".to_string());
    args.push(paths.home.join("hist").display().to_string());
    args.extend(["-e2dsa", "-z", "--name", "dropx"].map(str::to_string));
    if let Some(password) = password {
        args.push("-a".to_string());
        args.push(format!("me:{password}"));
    }
    args.extend(extra.iter().cloned());
    args
}

/// The mount point per folder: empty (the root) for a single folder,
/// otherwise a unique name.
fn mount_names(folders: &[PathBuf]) -> Vec<String> {
    if folders.len() <= 1 {
        return folders.iter().map(|_| String::new()).collect();
    }
    let mut used: Vec<String> = vec![".dropx".to_string(), ".dropx-ctl".to_string()];
    folders
        .iter()
        .map(|folder| {
            let base = folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| "shared".to_string());
            let mut name = base.clone();
            let mut number = 2;
            while used.iter().any(|taken| taken.eq_ignore_ascii_case(&name)) {
                name = format!("{base}-{number}");
                number += 1;
            }
            used.push(name.clone());
            name
        })
        .collect()
}

/// Runs copyparty as a child in this process and stops it when nothing has
/// been transferred for a while, when the phone asks it to stop, when the
/// owner process exits, or when it exits on its own. Its output is mirrored
/// to stdout.
pub fn serve_foreground(paths: &Paths, opts: &ServerOptions, owner: Option<u32>) -> Result<()> {
    paths.ensure()?;
    let config = Config::load(paths);
    let folders = if opts.folders.is_empty() {
        vec![config.primary_folder()]
    } else {
        opts.folders.clone()
    };
    for folder in &folders {
        fs::create_dir_all(folder)?;
    }
    let port = if opts.port == 0 {
        config.port
    } else {
        opts.port
    };
    // Starting a second server would overwrite the running one's state and
    // then die on the busy port, leaving `status` describing a server that
    // isn't the one answering.
    if let ServerStatus::Running(state) = status(paths) {
        return Err(Error::Msg(format!(
            "dropx is already running on port {} (pid {}); stop it first with dropx stop",
            state.port, state.pid
        )));
    }

    let info = paths.info_dir();
    fs::create_dir_all(&info)?;
    let primary = folders.first().cloned().unwrap_or_default();
    let info_json = serde_json::json!({ "folder": tilde(&primary), "idle": opts.idle_minutes });
    fs::write(info.join("info.json"), info_json.to_string())?;

    let ctl = paths.ctl_dir();
    fs::create_dir_all(&ctl)?;
    // Only the stop request goes stale; clipboard entries the phone left
    // here are history and stay across restarts.
    let _ = fs::remove_file(ctl.join("stop"));
    fs::create_dir_all(crate::clipboard::incoming_clip_dir(paths))?;
    fs::create_dir_all(paths.home.join("hist"))?;

    let script = runtime::copyparty_script(paths)?;
    let password = opts
        .password
        .clone()
        .filter(|password| !password.is_empty());
    let args = copyparty_args(
        &script,
        paths,
        &folders,
        port,
        password.as_deref(),
        &opts.extra,
    );
    let mut command = Command::new("python3");
    command
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Its own group, so stopping it also stops anything it spawned without
    // taking the supervisor down first.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn()?;
    let child_pid = child.id();

    let state = ServerState {
        pid: std::process::id(),
        port,
        folders: folders.clone(),
        idle_minutes: opts.idle_minutes,
        password: password.is_some(),
        started: now_secs(),
    };
    fs::write(
        paths.state_file(),
        serde_json::to_string_pretty(&state)? + "\n",
    )?;

    if opts.idle_minutes > 0 {
        keep_awake();
    }

    let done = Arc::new(AtomicBool::new(false));
    let last_used = Arc::new(AtomicU64::new(now_secs()));
    let watcher = {
        let done = Arc::clone(&done);
        let last_used = Arc::clone(&last_used);
        let ctl = ctl.clone();
        let idle_minutes = opts.idle_minutes;
        thread::spawn(move || {
            watch(
                child_pid,
                port,
                &ctl,
                idle_minutes,
                owner,
                &done,
                &last_used,
            );
        })
    };

    let stderr_thread = child.stderr.take().map(spawn_mirror);
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| Error::Msg("copyparty produced no output".to_string()))?;
    let mut reader = BufReader::new(stdout);
    let mut raw = Vec::new();
    loop {
        raw.clear();
        match reader.read_until(b'\n', &mut raw) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let plain = strip_ansi(&String::from_utf8_lossy(&raw));
        if is_transfer_line(&plain) {
            last_used.store(now_secs(), Ordering::Relaxed);
        }
        print!("{plain}");
        let _ = std::io::stdout().flush();
    }

    let exit = child.wait()?;
    done.store(true, Ordering::Relaxed);
    let _ = watcher.join();
    if let Some(handle) = stderr_thread {
        let _ = handle.join();
    }
    if read_state(paths).is_some_and(|state| state.pid == std::process::id()) {
        remove_state(paths)?;
    }
    if !exit.success() && exit.code().is_some() {
        eprintln!("dropx: the server exited with {exit}");
    }
    Ok(())
}

/// One second is enough to notice the phone's stop file or a dead owner;
/// idle checks run every five seconds like the Python version.
fn watch(
    child_pid: u32,
    port: u16,
    ctl: &Path,
    idle_minutes: u64,
    owner: Option<u32>,
    done: &AtomicBool,
    last_used: &AtomicU64,
) {
    let mut tracker = IdleTracker::new(idle_minutes);
    let mut received = 0u64;
    let mut last_probe = Instant::now();
    let mut known_activity = last_used.load(Ordering::Relaxed);
    tracker.touch(Duration::from_secs(known_activity));
    let mut seconds = 0u64;
    while !done.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(1000));
        seconds += 1;
        if done.load(Ordering::Relaxed) {
            return;
        }
        if ctl_has_files(ctl) {
            println!("dropx: stopped from the phone");
            // Let copyparty answer the PUT that wrote the file.
            thread::sleep(Duration::from_secs(2));
            stop_child(child_pid);
            return;
        }
        // Checking the owner spawns `ps`; every few seconds is plenty to
        // notice a quit, and this loop runs for the whole session.
        if seconds.is_multiple_of(5) && owner_gone(owner, owner_alive) {
            println!("dropx: the app that started the server is gone; stopping");
            stop_child(child_pid);
            return;
        }
        if idle_minutes == 0 {
            continue;
        }
        let now = Duration::from_secs(now_secs());
        let activity = last_used.load(Ordering::Relaxed);
        if activity != known_activity {
            known_activity = activity;
            tracker.touch(now);
        }
        if last_probe.elapsed() < IDLE_PROBE {
            continue;
        }
        last_probe = Instant::now();
        let current = bytes_received(child_pid);
        if current.saturating_sub(received) > ACTIVITY_BYTES || transferring(port) {
            tracker.touch(now);
        }
        received = current;
        if tracker.should_stop(now) {
            println!("dropx: stopped after {idle_minutes} minutes without a transfer");
            stop_child(child_pid);
            return;
        }
    }
}

/// True when an owner was given and its process is gone. A server started
/// from a terminal has no owner and never stops this way.
fn owner_gone(owner: Option<u32>, is_alive: impl Fn(u32) -> bool) -> bool {
    owner.is_some_and(|pid| pid != 0 && !is_alive(pid))
}

/// Whether the phone asked the server to stop. Only regular files count:
/// `clip/` holds clipboard entries and is not a request.
fn ctl_has_files(dir: &Path) -> bool {
    fs::read_dir(dir)
        .map(|items| {
            items.flatten().any(|item| {
                let name = item.file_name().to_string_lossy().into_owned();
                !name.starts_with('.') && item.file_type().is_ok_and(|kind| kind.is_file())
            })
        })
        .unwrap_or(false)
}

fn spawn_mirror<R: Read + Send + 'static>(stream: R) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut raw = Vec::new();
        loop {
            raw.clear();
            match reader.read_until(b'\n', &mut raw) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            print!("{}", String::from_utf8_lossy(&raw));
            let _ = std::io::stdout().flush();
        }
    })
}

/// Keeps the Mac from idle sleep while the server runs (not while it never
/// shuts down on its own). Failure is fine, e.g. when caffeinate is missing.
fn keep_awake() {
    let pid = std::process::id().to_string();
    let _ = Command::new("caffeinate")
        .arg("-i")
        .arg("-w")
        .arg(pid)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// Total bytes the process has read from the network: what a slow upload
/// moves even when it logs nothing.
fn bytes_received(pid: u32) -> u64 {
    let Ok(output) = Command::new("nettop")
        .args(["-P", "-L", "1", "-x", "-J", "bytes_in", "-p"])
        .arg(pid.to_string())
        .output()
    else {
        return 0;
    };
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let fields: Vec<&str> = line.split(',').collect();
        if let Some(value) = fields
            .get(1)
            .and_then(|field| field.trim().parse::<u64>().ok())
        {
            return value;
        }
    }
    0
}

/// True while a connection to the port has bytes queued, e.g. a long
/// download that logs nothing in the middle.
fn transferring(port: u16) -> bool {
    let Ok(output) = Command::new("netstat").args(["-an", "-p", "tcp"]).output() else {
        return false;
    };
    let suffix = format!(".{port}");
    String::from_utf8_lossy(&output.stdout).lines().any(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        fields.len() >= 6
            && fields[5] == "ESTABLISHED"
            && fields[3].ends_with(&suffix)
            && (fields[1] != "0" || fields[2] != "0")
    })
}

fn tilde(path: &Path) -> String {
    let home = home_dir();
    match path.strip_prefix(&home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or(0)
}

/// A copyparty request line as `(method, target)`, without ANSI colours or
/// the `@user` suffix.
pub(crate) fn log_request(line: &str) -> Option<(String, String)> {
    const METHODS: [&str; 9] = [
        "GET", "POST", "PUT", "DELETE", "MOVE", "COPY", "OPTIONS", "HEAD", "PROPFIND",
    ];
    let plain = strip_ansi(line);
    let rest = plain.split_once("LOG: ")?.1.trim_start();
    let mut parts = rest.splitn(2, char::is_whitespace);
    let method = parts.next()?;
    if !METHODS.contains(&method) {
        return None;
    }
    let mut target = parts.next()?.trim();
    target = target.split(" HTTP/").next().unwrap_or(target);
    target = match target.rsplit_once(' ') {
        Some((head, tail)) if tail.starts_with('@') => head,
        _ => target,
    };
    if target.is_empty() {
        return None;
    }
    Some((method.to_string(), target.to_string()))
}

/// Requests the phone app makes just by being open; they are not use.
pub(crate) fn is_poll_request(method: &str, target: &str) -> bool {
    match method {
        "OPTIONS" | "PROPFIND" | "HEAD" => true,
        "GET" => {
            let path = target.split('?').next().unwrap_or("");
            let query = target.split_once('?').map(|(_, query)| query).unwrap_or("");
            path.starts_with("/.dropx/")
                || path.starts_with("/favicon")
                || path.starts_with("/.cpr/")
                || query.starts_with("ls")
        }
        _ => false,
    }
}

/// Whether a log line is a real request (not a listing poll, not a summary).
pub fn is_transfer_line(line: &str) -> bool {
    log_request(line).is_some_and(|(method, target)| !is_poll_request(&method, &target))
}

/// The idle decision, separated from real clocks so it can be tested.
#[derive(Clone, Debug)]
pub struct IdleTracker {
    idle: Duration,
    grace: Duration,
    last_used: Duration,
    idle_since: Option<Duration>,
}

impl IdleTracker {
    /// `idle_minutes` 0 means the server never stops on its own.
    pub fn new(idle_minutes: u64) -> Self {
        Self {
            idle: Duration::from_secs(idle_minutes.saturating_mul(60)),
            grace: Duration::from_secs(2),
            last_used: Duration::ZERO,
            idle_since: None,
        }
    }

    /// Records activity at `now`.
    pub fn touch(&mut self, now: Duration) {
        self.last_used = now;
        self.idle_since = None;
    }

    /// Records activity when the line is a transfer.
    pub fn observe_line(&mut self, line: &str, now: Duration) {
        if is_transfer_line(line) {
            self.touch(now);
        }
    }

    pub fn is_idle(&self, now: Duration) -> bool {
        !self.idle.is_zero() && now.saturating_sub(self.last_used) > self.idle
    }

    /// True once the server has been idle past the limit and the short grace
    /// period for an in-flight transfer has passed.
    pub fn should_stop(&mut self, now: Duration) -> bool {
        if !self.is_idle(now) {
            self.idle_since = None;
            return false;
        }
        match self.idle_since {
            None => {
                self.idle_since = Some(now);
                false
            }
            Some(since) => now.saturating_sub(since) >= self.grace,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn value_after<'a>(args: &'a [String], flag: &str) -> Vec<&'a str> {
        args.windows(2)
            .filter(|pair| pair[0] == flag)
            .map(|pair| pair[1].as_str())
            .collect()
    }

    #[test]
    fn copyparty_args_mount_the_only_folder_at_the_root() {
        let paths = Paths {
            home: PathBuf::from("/tmp/dropx-home"),
        };
        let script = PathBuf::from("/tmp/copyparty-sfx.py");
        let args = copyparty_args(
            &script,
            &paths,
            &[PathBuf::from("/tmp/only")],
            4000,
            None,
            &[],
        );

        assert_eq!(args[0], "-u");
        assert_eq!(args[1], "/tmp/copyparty-sfx.py");
        assert_eq!(value_after(&args, "-p"), ["4000"]);
        assert_eq!(
            value_after(&args, "-v"),
            [
                "/tmp/only::rw",
                "/tmp/dropx-home/info:.dropx:r",
                "/tmp/dropx-home/ctl:.dropx-ctl:w"
            ]
        );
        assert_eq!(value_after(&args, "--hist"), ["/tmp/dropx-home/hist"]);
        for flag in ["-e2dsa", "-z"] {
            assert!(args.iter().any(|arg| arg == flag), "{flag}");
        }
        assert_eq!(value_after(&args, "--name"), ["dropx"]);
        assert!(!args.iter().any(|arg| arg.ends_with(",me")));
        assert_eq!(value_after(&args, "-a"), Vec::<&str>::new());
    }

    #[test]
    fn several_folders_get_unique_readable_mounts() {
        let paths = Paths {
            home: PathBuf::from("/tmp/home"),
        };
        let script = PathBuf::from("/tmp/sfx.py");
        let folders = vec![
            PathBuf::from("/a/Photos"),
            PathBuf::from("/b/Photos"),
            PathBuf::from("/c/.dropx"),
            PathBuf::from("/d/Notes"),
        ];
        let extra = vec!["--foo".to_string(), "bar".to_string()];
        let args = copyparty_args(&script, &paths, &folders, 1, Some("s3cret"), &extra);

        let mounts = value_after(&args, "-v");
        assert_eq!(
            mounts[..4],
            [
                "/a/Photos:Photos:rw,me",
                "/b/Photos:Photos-2:rw,me",
                "/c/.dropx:.dropx-2:rw,me",
                "/d/Notes:Notes:rw,me"
            ]
        );
        assert_eq!(mounts.len(), 6);
        assert_eq!(value_after(&args, "-a"), ["me:s3cret"]);
        assert_eq!(args[args.len() - 2], "--foo");
        assert_eq!(args.last().map(String::as_str), Some("bar"));
    }

    #[test]
    fn a_folder_named_dot_dropx_gets_another_mount() {
        let names = mount_names(&[
            PathBuf::from("/x/.dropx"),
            PathBuf::from("/y/.dropx-ctl"),
            PathBuf::from("/z/.dropx"),
        ]);
        assert_eq!(names, [".dropx-2", ".dropx-ctl-2", ".dropx-3"]);
    }

    #[test]
    fn a_single_folder_needs_no_mount_name() {
        assert_eq!(mount_names(&[PathBuf::from("/only")]), [""]);
        assert!(mount_names(&[]).is_empty());
    }

    #[test]
    fn transfer_lines_are_activity_but_polls_are_not() {
        for line in [
            "16:44:43.742 127.0.0.1 62647        LOG: GET  /a.txt @*",
            "16:44:43.785 127.0.0.1 62648        LOG: PUT  /up.md @*",
            "16:44:43.900 127.0.0.1 62649        LOG: POST /photo.jpg @*",
            "16:44:43.901 127.0.0.1 62650        LOG: DELETE /old.txt @*",
            "\u{1b}[36m16:44:43\u{1b}[0m 127.0.0.1 62651        LOG: PUT  /big.bin @*",
        ] {
            assert!(is_transfer_line(line), "{line}");
        }
        for line in [
            "16:44:43.802 127.0.0.1 62652        LOG: OPTIONS / @*",
            "16:44:43.816 127.0.0.1 62653        LOG: HEAD /up.md @*",
            "16:44:43.817 127.0.0.1 62654        LOG: PROPFIND / @*",
            "16:44:43.818 127.0.0.1 62655        LOG: GET  /?ls @*",
            "16:44:43.819 127.0.0.1 62656        LOG: GET  /folder/sub?ls&dots=1 @*",
            "16:44:43.820 127.0.0.1 62657        LOG: GET  /.dropx/info.json @*",
            "16:44:43.821 127.0.0.1 62658        LOG: GET  /favicon.ico @*",
            "16:44:43.822 127.0.0.1 62659        LOG: GET  /.cpr/whatever @*",
            "16:44:43.786 127.0.0.1 62648        LOG: 9.15K 13.4M/s 9.15K 12.9M/s n0 wrote 9375/9375 bytes",
            "16:44:36.162 root                   LOG: opening sessions-db /tmp/sessions.db",
            "plain text",
        ] {
            assert!(!is_transfer_line(line), "{line}");
        }
    }

    #[test]
    fn idle_tracker_waits_for_the_grace_period() {
        let mut tracker = IdleTracker::new(10);
        tracker.touch(Duration::ZERO);
        assert!(!tracker.is_idle(Duration::from_secs(600)));
        assert!(tracker.is_idle(Duration::from_secs(601)));
        assert!(!tracker.should_stop(Duration::from_secs(601)));
        assert!(!tracker.should_stop(Duration::from_secs(602)));
        assert!(tracker.should_stop(Duration::from_secs(604)));

        tracker.touch(Duration::from_secs(605));
        assert!(!tracker.should_stop(Duration::from_secs(606)));
    }

    #[test]
    fn idle_tracker_with_zero_never_stops() {
        let mut tracker = IdleTracker::new(0);
        assert!(!tracker.should_stop(Duration::from_secs(999_999)));
    }

    #[test]
    fn a_dead_owner_stops_the_server_but_a_live_one_does_not() {
        assert!(!owner_gone(Some(42), |pid| pid == 42));
        assert!(owner_gone(Some(7), |pid| pid == 42));
        assert!(!owner_gone(None, |_| false));
        assert!(!owner_gone(Some(0), |_| false));
    }

    #[test]
    fn a_transfer_line_keeps_the_server_alive() {
        let mut tracker = IdleTracker::new(1);
        tracker.touch(Duration::ZERO);
        tracker.observe_line(
            "16:44:43.785 127.0.0.1 62648        LOG: PUT  /big.bin @*",
            Duration::from_secs(59),
        );
        assert!(!tracker.should_stop(Duration::from_secs(118)));
        assert!(!tracker.should_stop(Duration::from_secs(121)));
        assert!(tracker.should_stop(Duration::from_secs(123)));
    }

    #[test]
    fn a_poll_does_not_keep_the_server_alive() {
        let mut tracker = IdleTracker::new(1);
        tracker.touch(Duration::ZERO);
        tracker.observe_line("LOG: GET  /?ls @*", Duration::from_secs(59));
        assert!(tracker.is_idle(Duration::from_secs(61)));
    }

    #[test]
    fn tilde_shortens_the_home_folder() {
        let home = home_dir();
        assert_eq!(tilde(&home), "~");
        assert_eq!(tilde(&home.join("Downloads/dropx")), "~/Downloads/dropx");
        assert_eq!(tilde(Path::new("/elsewhere")), "/elsewhere");
    }

    #[test]
    fn recent_log_keeps_the_tail() {
        let temp = TempDir::new("server-log");
        let paths = temp.paths();
        paths.ensure().unwrap();
        assert_eq!(recent_log(&paths, 5), "");
        fs::write(paths.log_file(), "one\ntwo\nthree\n").unwrap();
        assert_eq!(recent_log(&paths, 2), "two\nthree");
        assert_eq!(recent_log(&paths, 10), "one\ntwo\nthree");
    }

    #[test]
    fn stop_removes_a_stale_state_file() {
        let temp = TempDir::new("server-stale");
        let paths = temp.paths();
        paths.ensure().unwrap();
        let port = (45_900..46_000)
            .find(|port| net::port_free(*port))
            .expect("a free port");
        fs::write(
            paths.state_file(),
            format!(
                r#"{{"pid": 999999999, "port": {port}, "folders": [], "idle_minutes": 1, "password": false, "started": 0}}"#
            ),
        )
        .unwrap();
        assert_eq!(status(&paths), ServerStatus::Stopped);
        assert!(!stop(&paths, Some(port)).unwrap());
        assert!(!paths.state_file().exists());
    }

    #[test]
    fn a_corrupt_state_file_is_stopped() {
        let temp = TempDir::new("server-corrupt");
        let paths = temp.paths();
        paths.ensure().unwrap();
        fs::write(paths.state_file(), "{not json").unwrap();
        assert_eq!(status(&paths), ServerStatus::Stopped);
    }

    #[test]
    #[ignore = "starts the real bundled copyparty server"]
    fn serves_and_stops_on_request() {
        let temp = TempDir::new("server-integration");
        let paths = temp.paths();
        let folder = temp.path().join("shared");
        fs::create_dir_all(&folder).unwrap();
        let port = (45_000..46_000)
            .find(|port| net::port_free(*port))
            .expect("a free port");
        let opts = ServerOptions {
            folders: vec![folder],
            port,
            idle_minutes: 0,
            password: None,
            extra: Vec::new(),
        };
        let serve_paths = paths.clone();
        let handle = thread::spawn(move || serve_foreground(&serve_paths, &opts, None));
        let mut listening = false;
        for _ in 0..100 {
            if net::listening(port) {
                listening = true;
                break;
            }
            thread::sleep(Duration::from_millis(200));
        }
        assert!(listening, "copyparty did not start");
        request_stop(&paths).unwrap();
        handle.join().unwrap().unwrap();
        assert!(!net::listening(port));
    }
}
