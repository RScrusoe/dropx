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

/// Publishes text at `/.dropx/clip.txt`, where the phone app reads it and puts
/// it on its clipboard.
pub fn send_clipboard(paths: &Paths, text: &str) -> Result<PathBuf> {
    let info = paths.info_dir();
    fs::create_dir_all(&info)?;
    let target = info.join("clip.txt");
    fs::write(&target, text)?;
    Ok(target)
}

/// The newest `.txt` or `.md` in the primary shared folder that did not come
/// from this Mac, with its text.
pub fn newest_text_from_phone(paths: &Paths) -> Result<Option<(PathBuf, String)>> {
    Ok(recent_texts_from_phone(paths, 1)?.into_iter().next())
}

/// The newest `limit` text files from the phone, newest first, each with its
/// text. Files this Mac sent and hidden files are not included.
pub fn recent_texts_from_phone(paths: &Paths, limit: usize) -> Result<Vec<(PathBuf, String)>> {
    let folder = Config::load(paths).primary_folder();
    let sent = load_sent(paths);
    let Ok(items) = fs::read_dir(&folder) else {
        return Ok(Vec::new());
    };
    let mut newest: Vec<(SystemTime, PathBuf)> = Vec::new();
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
        newest.push((meta.modified().unwrap_or(UNIX_EPOCH), item.path()));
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
        assert_eq!(first, paths.info_dir().join("clip.txt"));
        assert_eq!(fs::read_to_string(&first).unwrap(), "hello");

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
        for (name, text) in [("a.txt", "one"), ("b.md", "two"), ("c.txt", "three")] {
            fs::write(folder.join(name), text).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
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
