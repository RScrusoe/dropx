//! Transfer history: a capped JSON-lines file, plus parsing of copyparty's
//! request log.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::Result;
use crate::config::{Config, Paths};
use crate::server::{is_poll_request, log_request};

/// Keep the file small; older transfers fall off the end.
const MAX_LINES: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    In,
    Out,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub direction: Direction,
    pub at: u64,
}

/// Appends one entry, trimming the file when it grows past the cap.
pub fn record(paths: &Paths, e: &HistoryEntry) -> Result<()> {
    append(paths, std::slice::from_ref(e))
}

fn append(paths: &Paths, entries: &[HistoryEntry]) -> Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    paths.ensure()?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(paths.history_file())?;
    for entry in entries {
        let line = serde_json::to_string(entry)?;
        writeln!(file, "{line}")?;
    }
    drop(file);
    trim(paths)?;
    Ok(())
}

fn trim(paths: &Paths) -> Result<()> {
    let bytes = fs::read(paths.history_file())?;
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if lines.len() <= MAX_LINES {
        return Ok(());
    }
    let mut kept = lines[lines.len() - MAX_LINES..].join("\n");
    kept.push('\n');
    fs::write(paths.history_file(), kept)?;
    Ok(())
}

/// The newest entries first. `limit` 0 means all of them.
pub fn load(paths: &Paths, limit: usize) -> Result<Vec<HistoryEntry>> {
    let bytes = match fs::read(paths.history_file()) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut entries: Vec<HistoryEntry> = text
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    // Older versions stored the raw up2k chunk description as the name.
    for entry in &mut entries {
        entry.name = clean_name(&entry.name);
    }
    entries.reverse();
    if limit > 0 {
        entries.truncate(limit);
    }
    Ok(entries)
}

pub fn clear(paths: &Paths) -> Result<()> {
    match fs::remove_file(paths.history_file()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// A file name and its direction from one copyparty request line. Polls from
/// an open app (`?ls`, OPTIONS, HEAD, ...) are not transfers.
pub fn parse_log_line(line: &str) -> Option<(String, Direction)> {
    let (method, target) = log_request(line)?;
    if is_poll_request(&method, &target) {
        return None;
    }
    let direction = match method.as_str() {
        "GET" => Direction::Out,
        "PUT" | "POST" => Direction::In,
        _ => return None,
    };
    let path = target.split('?').next().unwrap_or("").trim();
    // The clipboard and stop channels are control traffic, not files.
    if path.starts_with("/.dropx") {
        return None;
    }
    let name = clean_name(&percent_decode(path.rsplit('/').next().unwrap_or("")));
    if name.is_empty() {
        return None;
    }
    Some((name, direction))
}

/// up2k sometimes logs a chunk description instead of a path segment, as
/// `' json={'hash': …, 'name': 'real name.txt', …}`. The real name is inside.
fn clean_name(raw: &str) -> String {
    let trimmed = raw.trim();
    for marker in ["'name':", "\"name\":"] {
        if let Some(pos) = trimmed.find(marker) {
            let after = trimmed[pos + marker.len()..].trim_start();
            let mut chars = after.chars();
            if let Some(quote) = chars.next()
                && (quote == '\'' || quote == '"')
            {
                let rest = &after[1..];
                if let Some(end) = rest.find(quote) {
                    return rest[..end].trim().to_string();
                }
            }
        }
    }
    trimmed.to_string()
}

/// Records the transfers found in a whole log, skipping ones already in the
/// history. Entries are identified by path, direction and the file's mtime
/// (0 when the file is gone), so syncing the same log twice adds nothing.
pub fn sync_from_log(paths: &Paths, log: &str) -> Result<usize> {
    let folder = Config::load(paths).primary_folder();
    let mut seen: HashSet<(PathBuf, &'static str, u64)> = load(paths, 0)?
        .into_iter()
        .map(|entry| (entry.path, direction_key(entry.direction), entry.at))
        .collect();
    let mut fresh = Vec::new();
    for line in log.lines() {
        let Some((name, direction)) = parse_log_line(line) else {
            continue;
        };
        let path = folder.join(&name);
        let meta = fs::metadata(&path).ok();
        let at = meta
            .as_ref()
            .and_then(|meta| meta.modified().ok())
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|since| since.as_secs())
            .unwrap_or(0);
        let bytes = meta.map(|meta| meta.len()).unwrap_or(0);
        if !seen.insert((path.clone(), direction_key(direction), at)) {
            continue;
        }
        fresh.push(HistoryEntry {
            name,
            path,
            bytes,
            direction,
            at,
        });
    }
    append(paths, &fresh)?;
    Ok(fresh.len())
}

fn direction_key(direction: Direction) -> &'static str {
    match direction {
        Direction::In => "in",
        Direction::Out => "out",
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let high = (bytes[i + 1] as char).to_digit(16);
            let low = (bytes[i + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                out.push((high * 16 + low) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn entry(name: &str, direction: Direction, at: u64) -> HistoryEntry {
        HistoryEntry {
            name: name.to_string(),
            path: PathBuf::from("/tmp").join(name),
            bytes: 10,
            direction,
            at,
        }
    }

    #[test]
    fn parses_transfer_lines_and_ignores_polls() {
        assert_eq!(
            parse_log_line("16:44:43.742 127.0.0.1 62647        LOG: GET  /a.txt @*"),
            Some(("a.txt".to_string(), Direction::Out))
        );
        assert_eq!(
            parse_log_line("16:44:43.785 127.0.0.1 62648        LOG: PUT  /up.md @*"),
            Some(("up.md".to_string(), Direction::In))
        );
        assert_eq!(
            parse_log_line("16:44:43.900 127.0.0.1 62649        LOG: POST /photo.jpg @*"),
            Some(("photo.jpg".to_string(), Direction::In))
        );
        assert_eq!(
            parse_log_line("LOG: GET  /my%20file.txt @*"),
            Some(("my file.txt".to_string(), Direction::Out))
        );

        for poll in [
            "LOG: OPTIONS / @*",
            "LOG: HEAD /up.md @*",
            "LOG: PROPFIND / @*",
            "LOG: GET  /?ls @*",
            "LOG: GET  /folder/sub?ls&dots=1 @*",
            "LOG: GET  /.dropx/info.json @*",
            "LOG: PUT  /.dropx-ctl/clip/1797949254000.txt @*",
            "LOG: PUT  /.dropx-ctl/stop @*",
            "LOG: GET  /favicon.ico @*",
            "LOG: GET  /.cpr/something @*",
        ] {
            assert_eq!(parse_log_line(poll), None, "{poll}");
        }

        assert_eq!(
            parse_log_line("LOG:      /a.txt plain 200,  6B 12.9K/s"),
            None
        );
        assert_eq!(
            parse_log_line("16:44:36.162 root   LOG: opening sessions-db"),
            None
        );
        assert_eq!(parse_log_line("random text"), None);
        // up2k logs a chunk description as the path segment now and then.
        assert_eq!(
            parse_log_line(
                "16:44:43.820 127.0.0.1 62657  LOG: PUT  /copyparty/' json={'hash': '1 chunks', 'name': 'text 2026-12-22 19.50.54.txt', 'lmod': 1797949254, 'size': 50}"
            ),
            Some(("text 2026-12-22 19.50.54.txt".to_string(), Direction::In))
        );
    }

    #[test]
    fn a_stored_chunk_blob_is_cleaned_on_load() {
        let temp = TempDir::new("history-blob");
        let paths = temp.paths();
        let mut e = entry("x", Direction::In, 1);
        e.name = "' json={'hash': '1 chunks', 'name': 'text 2026-12-22 19.50.54.txt', 'lmod': 1, 'size': 50}".into();
        record(&paths, &e).unwrap();
        let loaded = load(&paths, 10).unwrap();
        assert_eq!(loaded[0].name, "text 2026-12-22 19.50.54.txt");
    }

    #[test]
    fn records_loads_and_clears() {
        let temp = TempDir::new("history-basics");
        let paths = temp.paths();
        record(&paths, &entry("a.txt", Direction::In, 1)).unwrap();
        record(&paths, &entry("b.txt", Direction::Out, 2)).unwrap();

        let loaded = load(&paths, 10).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].name, "b.txt");
        assert_eq!(loaded[1].name, "a.txt");
        assert_eq!(load(&paths, 1).unwrap().len(), 1);
        assert_eq!(load(&paths, 0).unwrap().len(), 2);

        clear(&paths).unwrap();
        assert!(load(&paths, 10).unwrap().is_empty());
        clear(&paths).unwrap();
    }

    #[test]
    fn malformed_lines_are_skipped() {
        let temp = TempDir::new("history-malformed");
        let paths = temp.paths();
        paths.ensure().unwrap();
        let mut text = serde_json::to_string(&entry("ok.txt", Direction::In, 1)).unwrap();
        text.push('\n');
        text.push_str("not json\n");
        text.push_str("{\"name\":\"half\"}\n");
        fs::write(paths.history_file(), text).unwrap();
        let loaded = load(&paths, 10).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "ok.txt");
    }

    #[test]
    fn the_file_is_capped() {
        let temp = TempDir::new("history-cap");
        let paths = temp.paths();
        paths.ensure().unwrap();
        let line = serde_json::to_string(&entry("old.txt", Direction::In, 0)).unwrap();
        fs::write(paths.history_file(), (line + "\n").repeat(MAX_LINES + 5)).unwrap();
        record(&paths, &entry("new.txt", Direction::Out, 9)).unwrap();
        let text = fs::read_to_string(paths.history_file()).unwrap();
        assert_eq!(text.lines().count(), MAX_LINES);
        assert!(text.contains("new.txt"));
    }

    #[test]
    fn syncing_a_log_adds_each_transfer_once() {
        let temp = TempDir::new("history-sync");
        let paths = temp.paths();
        let folder = temp.path().join("shared");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.txt"), "hello").unwrap();
        let config = Config {
            folders: vec![folder],
            ..Config::default()
        };
        config.save(&paths).unwrap();

        let log = "\
LOG: GET  /a.txt @*
LOG: GET  /a.txt @*
LOG: GET  /?ls @*
LOG: OPTIONS / @*
LOG: PUT  /missing.bin @*
";
        assert_eq!(sync_from_log(&paths, log).unwrap(), 2);
        assert_eq!(sync_from_log(&paths, log).unwrap(), 0);

        let loaded = load(&paths, 10).unwrap();
        assert_eq!(loaded.len(), 2);
        let incoming = loaded
            .iter()
            .find(|entry| entry.direction == Direction::In)
            .unwrap();
        assert_eq!(incoming.name, "missing.bin");
        let outgoing = loaded
            .iter()
            .find(|entry| entry.direction == Direction::Out)
            .unwrap();
        assert_eq!(outgoing.bytes, 5);
        assert!(outgoing.at > 0);
    }
}
