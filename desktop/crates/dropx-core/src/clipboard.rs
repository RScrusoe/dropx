//! Moving text between the Mac clipboard and the shared folder.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::{Config, Paths};
use crate::{Error, Result};

/// Names of clipboard files older versions left in a shared folder, so they
/// are not mistaken for something the phone sent.
const SENT_FILE: &str = "sent.json";

pub fn copy_text(text: &str) -> Result<()> {
    require_macos()?;
    let mut child = Command::new("pbcopy").stdin(Stdio::piped()).spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(text.as_bytes())?;
    }
    let status = child.wait()?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::Msg("pbcopy failed".to_string()))
    }
}

pub fn paste_text() -> Result<String> {
    require_macos()?;
    let output = Command::new("pbpaste").output()?;
    if !output.status.success() {
        return Err(Error::Msg("pbpaste failed".to_string()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn require_macos() -> Result<()> {
    if cfg!(target_os = "macos") {
        Ok(())
    } else {
        Err(Error::Msg(
            "the clipboard is only available on macOS".to_string(),
        ))
    }
}

/// How many clipboard entries are kept on each side.
const CLIP_KEEP: usize = 20;
/// How much of an entry the index shows.
const PREVIEW_CHARS: usize = 80;

/// Where the Mac publishes clipboard entries for the phone: `index.json` plus
/// one text file per entry, served read-only at `/.dropx/clip/`.
pub fn outgoing_clip_dir(paths: &Paths) -> PathBuf {
    paths.info_dir().join("clip")
}

/// Where the phone puts text for the Mac, served writable at
/// `/.dropx-ctl/clip/`.
pub fn incoming_clip_dir(paths: &Paths) -> PathBuf {
    paths.ctl_dir().join("clip")
}

/// Publishes text as a clipboard entry, not a file in a shared folder: one
/// text file plus the index the phone reads, and `clip.txt` for older apps.
pub fn send_clipboard(paths: &Paths, text: &str) -> Result<PathBuf> {
    let dir = outgoing_clip_dir(paths);
    fs::create_dir_all(&dir)?;
    let at = now_secs();
    let mut target = dir.join(format!("{at}.txt"));
    let mut n = 2;
    while target.exists() {
        target = dir.join(format!("{at}-{n}.txt"));
        n += 1;
    }
    fs::write(&target, text)?;
    // The single-file endpoint older phone apps read.
    fs::write(paths.info_dir().join("clip.txt"), text)?;
    prune(&dir, CLIP_KEEP)?;
    write_index(paths)?;
    Ok(target)
}

fn write_index(paths: &Paths) -> Result<()> {
    let items: Vec<serde_json::Value> = latest_texts(&outgoing_clip_dir(paths), CLIP_KEEP)?
        .iter()
        .map(|(path, text)| {
            serde_json::json!({
                "file": file_of(path),
                "at": stamp_of(path),
                "preview": preview(text),
                "link": first_link(text),
            })
        })
        .collect();
    let index = serde_json::json!({ "items": items });
    fs::write(
        outgoing_clip_dir(paths).join("index.json"),
        index.to_string(),
    )?;
    Ok(())
}

/// One line, whitespace collapsed, cut to `PREVIEW_CHARS`.
fn preview(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    let flat = line.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= PREVIEW_CHARS {
        return flat;
    }
    let cut: String = flat.chars().take(PREVIEW_CHARS).collect();
    format!("{cut}…")
}

fn first_link(text: &str) -> Option<String> {
    text.split_whitespace()
        .find(|w| w.starts_with("http://") || w.starts_with("https://"))
        .map(|w| w.trim_end_matches(['.', ',', ')', ']']).to_string())
}

fn file_of(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The number a clipboard entry is named after (seconds or milliseconds since
/// the epoch, depending on who wrote it); 0 when the name isn't a number.
fn stamp_of(path: &std::path::Path) -> u64 {
    path.file_stem()
        .and_then(|stem| stem.to_string_lossy().split('-').next().map(str::to_string))
        .and_then(|first| first.parse().ok())
        .unwrap_or(0)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or(0)
}

/// Text files in `dir`, newest first, at most `limit`, each with its text.
fn latest_texts(dir: &std::path::Path, limit: usize) -> Result<Vec<(PathBuf, String)>> {
    let Ok(items) = fs::read_dir(dir) else {
        return Ok(Vec::new());
    };
    let mut found: Vec<(u64, PathBuf)> = items
        .flatten()
        .filter_map(|item| {
            let path = item.path();
            let name = item.file_name().to_string_lossy().to_lowercase();
            if !(name.ends_with(".txt") || name.ends_with(".md")) {
                return None;
            }
            Some((stamp_of(&path), path))
        })
        .collect();
    found.sort_by_key(|item| std::cmp::Reverse(item.0));
    found.truncate(limit);
    let mut texts = Vec::new();
    for (_, path) in found {
        let text = String::from_utf8_lossy(&fs::read(&path)?).into_owned();
        texts.push((path, text));
    }
    Ok(texts)
}

/// Keeps the newest `keep` entries and drops the rest.
fn prune(dir: &std::path::Path, keep: usize) -> Result<()> {
    let Ok(items) = fs::read_dir(dir) else {
        return Ok(());
    };
    let mut names: Vec<(u64, PathBuf)> = items
        .flatten()
        .filter_map(|item| {
            let path = item.path();
            let name = item.file_name().to_string_lossy().to_lowercase();
            (name.ends_with(".txt") || name.ends_with(".md")).then(|| (stamp_of(&path), path))
        })
        .collect();
    names.sort_by_key(|item| std::cmp::Reverse(item.0));
    for (_, path) in names.into_iter().skip(keep) {
        let _ = fs::remove_file(path);
    }
    Ok(())
}

/// The texts this Mac sent to the phone, newest first.
pub fn outgoing_texts(paths: &Paths, limit: usize) -> Result<Vec<(PathBuf, String)>> {
    latest_texts(&outgoing_clip_dir(paths), limit)
}

/// The newest `.txt` or `.md` in the primary shared folder that did not come
/// from this Mac, with its text.
pub fn newest_text_from_phone(paths: &Paths) -> Result<Option<(PathBuf, String)>> {
    Ok(recent_texts_from_phone(paths, 1)?.into_iter().next())
}

/// The newest `limit` texts the phone sent, newest first: the clipboard
/// entries it puts in `/.dropx-ctl/clip/`, or, when there are none, text files
/// it uploaded to the shared folder (older apps).
pub fn recent_texts_from_phone(paths: &Paths, limit: usize) -> Result<Vec<(PathBuf, String)>> {
    let dir = incoming_clip_dir(paths);
    prune(&dir, 50)?;
    let from_phone = latest_texts(&dir, limit)?;
    if !from_phone.is_empty() {
        return Ok(from_phone);
    }
    let folder = Config::load(paths).primary_folder();
    let sent = load_sent(paths);
    let Ok(items) = fs::read_dir(&folder) else {
        return Ok(Vec::new());
    };
    let mut newest: Vec<(u64, PathBuf)> = Vec::new();
    for item in items.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || sent.contains(&name) {
            continue;
        }
        let lower = name.to_lowercase();
        if !(lower.ends_with(".txt") || lower.ends_with(".md")) {
            continue;
        }
        let Ok(meta) = item.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let modified = meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|since| since.as_secs())
            .unwrap_or(0);
        newest.push((modified, item.path()));
    }
    newest.sort_by_key(|item| std::cmp::Reverse(item.0));
    newest.truncate(limit.max(1));
    let mut texts = Vec::new();
    for (_, path) in newest {
        let text = String::from_utf8_lossy(&fs::read(&path)?).into_owned();
        texts.push((path, text));
    }
    Ok(texts)
}

fn sent_file(paths: &Paths) -> PathBuf {
    paths.home.join(SENT_FILE)
}

fn load_sent(paths: &Paths) -> Vec<String> {
    fs::read_to_string(sent_file(paths))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn the_clipboard_is_published_beside_the_phone_info() {
        let temp = TempDir::new("clipboard");
        let paths = temp.paths();
        let folder = temp.path().join("shared");
        fs::create_dir_all(&folder).unwrap();
        let config = Config {
            folders: vec![folder.clone()],
            ..Config::default()
        };
        config.save(&paths).unwrap();

        let first = send_clipboard(&paths, "hello").unwrap();
        assert!(first.starts_with(outgoing_clip_dir(&paths)));
        assert_eq!(fs::read_to_string(&first).unwrap(), "hello");
        let out = outgoing_texts(&paths, 5).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].1, "hello");
        // Older phone apps read the single file.
        assert_eq!(
            fs::read_to_string(paths.info_dir().join("clip.txt")).unwrap(),
            "hello"
        );
        let index: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(outgoing_clip_dir(&paths).join("index.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(index["items"][0]["file"], file_of(&first));

        fs::write(folder.join("from-phone.txt"), "phone text").unwrap();
        let found = newest_text_from_phone(&paths).unwrap().unwrap();
        assert_eq!(found.0, folder.join("from-phone.txt"));
        assert_eq!(found.1, "phone text");

        fs::write(folder.join(".hidden.txt"), "hidden").unwrap();
        fs::write(folder.join("image.jpg"), "not text").unwrap();
        let still = newest_text_from_phone(&paths).unwrap().unwrap();
        assert_eq!(still.0, folder.join("from-phone.txt"));
    }

    #[test]
    fn the_index_is_newest_first_with_previews_and_links() {
        let temp = TempDir::new("clipboard-index");
        let paths = temp.paths();
        send_clipboard(&paths, "first").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let last = send_clipboard(
            &paths,
            "see https://example.com/x\nand more\nlines that are long enough to be cut \
             because the preview keeps only the first line up to eighty characters",
        )
        .unwrap();
        let index: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(outgoing_clip_dir(&paths).join("index.json")).unwrap(),
        )
        .unwrap();
        let items = index["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["file"], file_of(&last));
        assert_eq!(items[0]["link"], "https://example.com/x");
        assert!(
            items[0]["preview"]
                .as_str()
                .unwrap()
                .starts_with("see https://example.com/x")
        );
        assert_eq!(items[1]["preview"], "first");
        assert!(items[1]["link"].is_null());
    }

    #[test]
    fn the_phone_clipboard_is_read_from_the_ctl_dir_first() {
        let temp = TempDir::new("clipboard-incoming");
        let paths = temp.paths();
        let folder = temp.path().join("shared");
        fs::create_dir_all(&folder).unwrap();
        Config {
            folders: vec![folder.clone()],
            ..Config::default()
        }
        .save(&paths)
        .unwrap();
        fs::write(folder.join("legacy.txt"), "from the folder").unwrap();
        let dir = incoming_clip_dir(&paths);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("1700000000000.txt"), "newer").unwrap();
        fs::write(dir.join("1700000005000.txt"), "newest").unwrap();
        let recent = recent_texts_from_phone(&paths, 5).unwrap();
        assert_eq!(recent[0].1, "newest");
        assert_eq!(recent[1].1, "newer");
        assert_eq!(
            recent.len(),
            2,
            "the ctl entries win over the folder fallback"
        );
    }

    #[test]
    fn recent_texts_come_back_newest_first() {
        let temp = TempDir::new("clipboard-recent");
        let paths = temp.paths();
        let folder = temp.path().join("shared");
        fs::create_dir_all(&folder).unwrap();
        Config {
            folders: vec![folder.clone()],
            ..Config::default()
        }
        .save(&paths)
        .unwrap();
        // The shared-folder fallback sorts by mtime, which has one-second resolution.
        fs::write(folder.join("b.md"), "two").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        fs::write(folder.join("c.txt"), "three").unwrap();
        let recent = recent_texts_from_phone(&paths, 2).unwrap();
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].1, "three");
        assert_eq!(recent[1].1, "two");
    }

    #[test]
    fn nothing_from_the_phone_is_empty() {
        let temp = TempDir::new("clipboard-empty");
        let paths = temp.paths();
        let folder = temp.path().join("shared");
        fs::create_dir_all(&folder).unwrap();
        let config = Config {
            folders: vec![folder],
            ..Config::default()
        };
        config.save(&paths).unwrap();
        assert_eq!(newest_text_from_phone(&paths).unwrap(), None);
    }
}
