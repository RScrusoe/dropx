//! Moving text between the Mac clipboard and the shared folder.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::{Config, Paths};
use crate::fsops;
use crate::{Error, Result};

/// File names this Mac put into the shared folder, so they are not mistaken
/// for something the phone sent.
const SENT_FILE: &str = "sent.json";
const MAX_SENT: usize = 1000;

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

/// Writes text into the primary shared folder as a timestamped file, for the
/// phone to download.
pub fn send_clipboard(paths: &Paths, text: &str) -> Result<PathBuf> {
    let folder = Config::load(paths).primary_folder();
    fs::create_dir_all(&folder)?;
    let name = format!("clipboard-{}.txt", timestamp());
    let target = fsops::unique_path(&folder, &name);
    fs::write(&target, text)?;
    mark_sent(paths, &target)?;
    Ok(target)
}

/// The newest `.txt` or `.md` in the primary shared folder that did not come
/// from this Mac, with its text.
pub fn newest_text_from_phone(paths: &Paths) -> Result<Option<(PathBuf, String)>> {
    let folder = Config::load(paths).primary_folder();
    let sent = load_sent(paths);
    let Ok(items) = fs::read_dir(&folder) else {
        return Ok(None);
    };
    let mut newest: Option<(SystemTime, PathBuf)> = None;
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
        let modified = meta.modified().unwrap_or(UNIX_EPOCH);
        if newest
            .as_ref()
            .map(|(time, _)| modified > *time)
            .unwrap_or(true)
        {
            newest = Some((modified, item.path()));
        }
    }
    let Some((_, path)) = newest else {
        return Ok(None);
    };
    let text = String::from_utf8_lossy(&fs::read(&path)?).into_owned();
    Ok(Some((path, text)))
}

fn timestamp() -> String {
    match Command::new("date").arg("+%Y%m%d-%H%M%S").output() {
        Ok(output) if output.status.success() => {
            let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !text.is_empty() {
                return text;
            }
            fallback_timestamp()
        }
        _ => fallback_timestamp(),
    }
}

fn fallback_timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or(0);
    format!("{secs}")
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

fn mark_sent(paths: &Paths, file: &Path) -> Result<()> {
    let Some(name) = file.file_name() else {
        return Ok(());
    };
    let name = name.to_string_lossy().into_owned();
    let mut names = load_sent(paths);
    if names.contains(&name) {
        return Ok(());
    }
    names.push(name);
    if names.len() > MAX_SENT {
        names.drain(..names.len() - MAX_SENT);
    }
    paths.ensure()?;
    fs::write(sent_file(paths), serde_json::to_string(&names)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn clipboard_files_are_unique_and_skipped_by_the_phone_reader() {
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
        assert!(first.starts_with(&folder));
        assert!(
            first
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("clipboard-")
        );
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
