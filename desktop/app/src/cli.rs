//! The terminal half of the binary: everything the app can do without a window.

use std::path::PathBuf;
use std::time::Duration;

use dropx_core::{
    Config, Direction, HistoryEntry, Paths, ServerOptions, ServerStatus, clipboard, fsops, history,
    net, qr, runtime, server,
};

const HELP: &str = "\
dropx - fast files between this Mac and your phone

  dropx                        open the app
  dropx start [FOLDER...]      share folders in the background
  dropx serve [FOLDER...]      share folders in this terminal (Ctrl+C stops)
  dropx stop                  stop the server
  dropx status [--json]       is it running, address, folders
  dropx logs [-f] [-n N]       server log, including transfer progress
  dropx send FILE...          put files or folders in the shared folder
  dropx clip                  copy the newest text from the phone
  dropx history [--clear]     transfers seen so far
  dropx qr                    print the address as a scannable QR code
  dropx open                  open the shared folder in Finder
  dropx web                   open the server in the browser
  dropx apk [--install]       show the APK, or install it over USB with adb
  dropx install               put dropx in ~/.local/bin
  dropx --version

Options for start/serve: --port N, --idle MINUTES, --password PASSWORD
Every command also has: dropx <command> --help
";

pub fn run() -> bool {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.is_empty() {
        return false;
    }
    if argv[0] == "--help" || argv[0] == "-h" || argv[0] == "help" {
        print!("{HELP}");
        return true;
    }
    if argv[0] == "--version" || argv[0] == "-V" {
        println!("dropx {}", env!("CARGO_PKG_VERSION"));
        return true;
    }
    if argv[0] == "app"
        || (argv[0].starts_with("--") && argv[0] != "--help" && argv[0] != "--version")
    {
        return false;
    }
    let result = match argv[0].as_str() {
        "start" => start(&argv[1..], false),
        "serve" | "_serve" => start(&argv[1..], true),
        "stop" => stop(&argv[1..]),
        "status" => status(&argv[1..]),
        "logs" => logs(&argv[1..]),
        "send" => send(&argv[1..]),
        "clip" => clip(),
        "history" => history_cmd(&argv[1..]),
        "qr" => qr_cmd(),
        "open" => open(),
        "web" => web(),
        "apk" => apk(&argv[1..]),
        "install" => install(),
        other => {
            eprintln!("dropx: unknown command: {other}\n");
            print!("{HELP}");
            std::process::exit(2);
        }
    };
    if let Err(e) = result {
        eprintln!("dropx: {e}");
        std::process::exit(1);
    }
    true
}

struct Args {
    raw: Vec<String>,
}

impl Args {
    fn new(raw: &[String]) -> Self {
        Self { raw: raw.to_vec() }
    }

    fn has(&self, flag: &str) -> bool {
        self.raw.iter().any(|a| a == flag)
    }

    fn value(&self, flag: &str) -> Option<String> {
        let i = self.raw.iter().position(|a| a == flag)?;
        self.raw.get(i + 1).cloned()
    }

    /// Arguments after `--`, handed to copyparty untouched.
    fn extra(&self) -> Vec<String> {
        match self.raw.iter().position(|a| a == "--") {
            Some(i) => self.raw[i + 1..].to_vec(),
            None => Vec::new(),
        }
    }

    fn positionals(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut skip = false;
        for a in &self.raw {
            if a == "--" {
                break;
            }
            if skip {
                skip = false;
                continue;
            }
            if a.starts_with('-') {
                skip = matches!(
                    a.as_str(),
                    "--port" | "--idle" | "--password" | "--owner" | "-n" | "--name"
                );
                continue;
            }
            out.push(a.clone());
        }
        out
    }
}

fn paths() -> Paths {
    Paths::discover()
}

fn config(paths: &Paths) -> Config {
    Config::load(paths)
}

fn folders(args: &Args, paths: &Paths) -> Vec<PathBuf> {
    let mut given = Vec::new();
    let mut it = args.raw.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--folder" => {
                if let Some(value) = it.next() {
                    given.push(expand(value));
                }
            }
            "--port" | "--idle" | "--password" | "--owner" | "-n" | "--name" => {
                it.next();
            }
            other if other.starts_with('-') => {}
            other => given.push(expand(other)),
        }
    }
    if given.is_empty() {
        config(paths).folders
    } else {
        given
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn expand(text: &str) -> PathBuf {
    if let Some(rest) = text.strip_prefix("~/") {
        return Paths::discover()
            .home
            .parent()
            .unwrap_or(std::path::Path::new(""))
            .join(rest);
    }
    PathBuf::from(text)
}

fn options(args: &Args, paths: &Paths) -> ServerOptions {
    let cfg = config(paths);
    ServerOptions {
        folders: folders(args, paths),
        port: args
            .value("--port")
            .and_then(|p| p.parse().ok())
            .unwrap_or(cfg.port),
        idle_minutes: args
            .value("--idle")
            .and_then(|p| p.parse().ok())
            .unwrap_or(cfg.idle_minutes),
        password: args
            .value("--password")
            .or_else(|| std::env::var("DROPX_PASSWORD").ok()),
        extra: args.extra(),
    }
}

fn start(raw: &[String], foreground: bool) -> dropx_core::Result<()> {
    let args = Args::new(raw);
    if args.has("--help") {
        println!("dropx start [FOLDER...] [--port N] [--idle MINUTES] [--password PASSWORD]");
        return Ok(());
    }
    let paths = paths();
    paths.ensure()?;
    let opts = options(&args, &paths);
    for folder in &opts.folders {
        std::fs::create_dir_all(folder)?;
    }
    let cfg = Config {
        folders: opts.folders.clone(),
        port: opts.port,
        idle_minutes: opts.idle_minutes,
        ..config(&paths)
    };
    cfg.save(&paths)?;

    if foreground {
        let owner = args.value("--owner").and_then(|pid| pid.parse().ok());
        return server::serve_foreground(&paths, &opts, owner);
    }
    let state = server::start_unowned(&paths, &opts)?;
    let url = format!("http://{}:{}", net::lan_address(), state.port);
    println!(
        "Shared folders: {}",
        opts.folders
            .iter()
            .map(|f| f.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    );
    println!("Address:        {url}");
    println!(
        "Password:       {}",
        if state.password {
            "on"
        } else {
            "off (anyone on this Wi-Fi can read and add files)"
        }
    );
    println!(
        "Stops:          {}",
        if state.idle_minutes == 0 {
            "only with dropx stop".to_string()
        } else {
            format!("after {} idle minutes", state.idle_minutes)
        }
    );
    if let Ok(q) = qr::Qr::encode(&url) {
        println!("\n{}", q.ascii());
    }
    Ok(())
}

fn stop(raw: &[String]) -> dropx_core::Result<()> {
    let args = Args::new(raw);
    let port = args.value("--port").and_then(|p| p.parse().ok());
    if server::stop(&paths(), port)? {
        println!("Stopped.");
    } else {
        println!("Nothing was running.");
    }
    Ok(())
}

fn status(raw: &[String]) -> dropx_core::Result<()> {
    let args = Args::new(raw);
    let paths = paths();
    let cfg = config(&paths);
    match server::status(&paths) {
        ServerStatus::Running(state) => {
            let address = format!("{}:{}", net::lan_address(), state.port);
            if args.has("--json") {
                println!(
                    "{}",
                    serde_json::json!({
                        "running": true,
                        "address": address,
                        "port": state.port,
                        "folders": state.folders,
                        "password": state.password,
                        "idle_minutes": state.idle_minutes,
                        "pid": state.pid,
                        "log": paths.log_file(),
                    })
                );
            } else {
                println!("Running on {address}");
                for f in &state.folders {
                    println!("  sharing {}", f.display());
                }
                println!("  password: {}", if state.password { "on" } else { "off" });
            }
        }
        ServerStatus::Stopped => {
            if args.has("--json") {
                println!(
                    "{}",
                    serde_json::json!({ "running": false, "folders": cfg.folders, "log": paths.log_file() })
                );
            } else {
                println!("Not running.");
            }
            std::process::exit(1);
        }
    }
    Ok(())
}

fn logs(raw: &[String]) -> dropx_core::Result<()> {
    let args = Args::new(raw);
    let path = paths().log_file();
    let n = args.value("-n").and_then(|n| n.parse().ok()).unwrap_or(40);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    for line in lines.iter().skip(lines.len().saturating_sub(n)) {
        println!("{line}");
    }
    if args.has("-f") {
        use std::io::Read;
        let mut file = std::fs::File::open(&path)?;
        use std::io::Seek;
        file.seek(std::io::SeekFrom::End(0))?;
        let mut buf = [0u8; 8192];
        loop {
            match file.read(&mut buf) {
                Ok(0) => std::thread::sleep(Duration::from_millis(300)),
                Ok(n) => print!("{}", String::from_utf8_lossy(&buf[..n])),
                Err(e) => return Err(e.into()),
            }
        }
    }
    Ok(())
}

fn send(raw: &[String]) -> dropx_core::Result<()> {
    let args = Args::new(raw);
    if args.has("--clipboard") {
        let text = clipboard::paste_text()?;
        clipboard::send_clipboard(&paths(), &text)?;
        println!("Sent the clipboard to the phone");
        return Ok(());
    }
    let files = args.positionals();
    if files.is_empty() {
        return Err(dropx_core::Error::Msg(
            "give one or more files, or --clipboard".into(),
        ));
    }
    let dest = config(&paths()).primary_folder();
    std::fs::create_dir_all(&dest)?;
    for f in files {
        let src = expand(&f);
        let out = fsops::copy_into(&src, &dest)?;
        let bytes = std::fs::metadata(&out).map_or(0, |m| m.len());
        let entry = HistoryEntry {
            name: out.file_name().map_or_else(
                || out.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            ),
            path: out.clone(),
            bytes,
            direction: Direction::Out,
            at: now(),
        };
        let _ = history::record(&paths(), &entry);
        println!("{}", out.display());
    }
    Ok(())
}

fn clip() -> dropx_core::Result<()> {
    match clipboard::newest_text_from_phone(&paths())? {
        Some((path, text)) => {
            clipboard::copy_text(&text)?;
            println!("Copied {} to the clipboard", path.display());
            Ok(())
        }
        None => Err(dropx_core::Error::Msg("nothing from the phone yet".into())),
    }
}

fn history_cmd(raw: &[String]) -> dropx_core::Result<()> {
    let args = Args::new(raw);
    if args.has("--clear") {
        history::clear(&paths())?;
        println!("History cleared.");
        return Ok(());
    }
    let paths = paths();
    if let Ok(log) = std::fs::read_to_string(paths.log_file()) {
        let _ = history::sync_from_log(&paths, &log);
    }
    for entry in history::load(&paths, 50)? {
        let verb = match entry.direction {
            Direction::In => "in ",
            Direction::Out => "out",
        };
        println!(
            "{verb}  {:>10}  {}  {}",
            fsops::human_size(entry.bytes),
            entry.name,
            entry.path.display()
        );
    }
    Ok(())
}

fn qr_cmd() -> dropx_core::Result<()> {
    let paths = paths();
    let port = server::status(&paths)
        .running_port()
        .unwrap_or(config(&paths).port);
    let q = qr::Qr::encode(&format!("http://{}:{port}/", net::lan_address()))?;
    println!("{}", q.ascii());
    Ok(())
}

fn open() -> dropx_core::Result<()> {
    fsops::open_path(&config(&paths()).primary_folder())
}

fn web() -> dropx_core::Result<()> {
    let paths = paths();
    let port = server::status(&paths)
        .running_port()
        .unwrap_or(config(&paths).port);
    fsops::open_path(std::path::Path::new(&format!(
        "http://{}:{port}",
        net::lan_address()
    )))
}

fn apk(raw: &[String]) -> dropx_core::Result<()> {
    let args = Args::new(raw);
    let path = runtime::apk_file(&paths())?;
    if args.has("--install") {
        let status = std::process::Command::new("adb")
            .args(["install", "-r"])
            .arg(&path)
            .status()?;
        if !status.success() {
            return Err(dropx_core::Error::Msg("adb install failed".into()));
        }
        return Ok(());
    }
    println!("{}", path.display());
    println!(
        "Or open the latest release: https://github.com/RScrusoe/dropx/releases/latest/download/dropx.apk"
    );
    Ok(())
}

fn install() -> dropx_core::Result<()> {
    let bin = Paths::discover()
        .home
        .parent()
        .unwrap_or(std::path::Path::new("/tmp"))
        .join(".local/bin");
    std::fs::create_dir_all(&bin)?;
    let target = bin.join("dropx");
    let me = std::env::current_exe()?;
    if me == target {
        println!("Already installed at {}", target.display());
        return Ok(());
    }
    std::fs::copy(&me, &target)?;
    println!(
        "Installed {}. Make sure ~/.local/bin is on your PATH.",
        target.display()
    );
    Ok(())
}

trait RunningPort {
    fn running_port(&self) -> Option<u16>;
}

impl RunningPort for ServerStatus {
    fn running_port(&self) -> Option<u16> {
        match self {
            ServerStatus::Running(state) => Some(state.port),
            ServerStatus::Stopped => None,
        }
    }
}
