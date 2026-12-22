//! File operations for the shared folder: listing, copying and Finder actions.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

use crate::config::home_dir;
use crate::{Error, Result};

/// One row of a folder listing.
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub bytes: u64,
    pub modified: u64,
}

/// Lists a directory, skipping dotfiles. Folders come first, then files by
/// name. A folder's `bytes` is its total size, recursively.
pub fn list_dir(dir: &Path) -> Result<Vec<Entry>> {
    list_dir_with(dir, true)
}

/// Like [`list_dir`], same entries and order, but a folder's `bytes` is 0 and
/// its tree is never walked: cheap even when a folder holds a lot of data.
pub fn list_dir_shallow(dir: &Path) -> Result<Vec<Entry>> {
    list_dir_with(dir, false)
}

fn list_dir_with(dir: &Path, measure_folders: bool) -> Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for item in fs::read_dir(dir)? {
        let item = item?;
        let name = item.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = item.path();
        let meta = item.metadata()?;
        let is_dir = meta.is_dir();
        entries.push(Entry {
            name,
            path: path.clone(),
            is_dir,
            bytes: match (is_dir, measure_folders) {
                (true, true) => dir_size(&path),
                (true, false) => 0,
                (false, _) => meta.len(),
            },
            modified: epoch_secs(meta.modified().ok()),
        });
    }
    // sort_by_cached_key lowercases each name once; the comparator would
    // allocate two strings per comparison.
    entries.sort_by_cached_key(|e| (!e.is_dir, e.name.to_lowercase(), e.name.clone()));
    Ok(entries)
}

fn dir_size(dir: &Path) -> u64 {
    let Ok(items) = fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0;
    for item in items.flatten() {
        if item.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(meta) = item.metadata() else {
            continue;
        };
        if meta.is_dir() {
            total += dir_size(&item.path());
        } else {
            total += meta.len();
        }
    }
    total
}

/// `dir/name`, or `dir/name (1)` style when it already exists.
pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.to_string());
    let suffix = path
        .extension()
        .map(|ext| format!(".{}", ext.to_string_lossy()))
        .unwrap_or_default();
    let mut number = 1;
    loop {
        let candidate = dir.join(format!("{stem} ({number}){suffix}"));
        if !candidate.exists() {
            return candidate;
        }
        number += 1;
    }
}

/// Copies a file or folder into `dest_dir` without overwriting anything.
pub fn copy_into(src: &Path, dest_dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(dest_dir)?;
    let name = src
        .file_name()
        .ok_or_else(|| Error::Msg(format!("cannot copy {}", src.display())))?;
    let target = unique_path(dest_dir, &name.to_string_lossy());
    copy_recursive(src, &target)?;
    Ok(target)
}

fn copy_recursive(src: &Path, dest: &Path) -> Result<()> {
    let meta = fs::metadata(src)?;
    if meta.is_dir() {
        fs::create_dir_all(dest)?;
        for item in fs::read_dir(src)? {
            let item = item?;
            copy_recursive(&item.path(), &dest.join(item.file_name()))?;
        }
    } else {
        fs::copy(src, dest)?;
    }
    Ok(())
}

/// A short, human unit for a byte count.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if value < 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}

pub fn open_path(path: &Path) -> Result<()> {
    run_command("open", &[path.as_os_str()])
}

pub fn reveal(path: &Path) -> Result<()> {
    run_command("open", &[OsStr::new("-R"), path.as_os_str()])
}

/// Moves a file or folder to `~/.Trash`, never overwriting.
pub fn trash(path: &Path) -> Result<()> {
    let trash = home_dir().join(".Trash");
    fs::create_dir_all(&trash)?;
    let name = path
        .file_name()
        .ok_or_else(|| Error::Msg(format!("cannot remove {}", path.display())))?;
    let target = unique_path(&trash, &name.to_string_lossy());
    if fs::rename(path, &target).is_ok() {
        return Ok(());
    }
    copy_recursive(path, &target)?;
    remove_path(path)?;
    Ok(())
}

fn remove_path(path: &Path) -> Result<()> {
    if fs::metadata(path)?.is_dir() {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}

fn run_command(program: &str, args: &[&OsStr]) -> Result<()> {
    let status = Command::new(program).args(args).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::Msg(format!("{program} failed: {status}")))
    }
}

fn epoch_secs(time: Option<std::time::SystemTime>) -> u64 {
    time.and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|since| since.as_secs())
        .unwrap_or(0)
}

/// How deep a search goes before giving up on a tree.
const SEARCH_DEPTH: usize = 12;

/// Entries under `roots` whose name contains `needle`, case-insensitively,
/// skipping dotfiles and hidden folders. Stops at `limit` matches. Folders
/// report 0 bytes: a search does not walk every subtree twice.
pub fn search(roots: &[PathBuf], needle: &str, limit: usize) -> Vec<Entry> {
    let needle = needle.to_lowercase();
    let mut found = Vec::new();
    if needle.is_empty() || limit == 0 {
        return found;
    }
    let mut stack: Vec<(PathBuf, usize)> = roots.iter().map(|root| (root.clone(), 0)).collect();
    while let Some((dir, depth)) = stack.pop() {
        if depth > SEARCH_DEPTH {
            continue;
        }
        let Ok(items) = fs::read_dir(&dir) else {
            continue;
        };
        for item in items.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let Ok(meta) = item.metadata() else {
                continue;
            };
            let path = item.path();
            let is_dir = meta.is_dir();
            if name.to_lowercase().contains(&needle) {
                found.push(Entry {
                    name,
                    path: path.clone(),
                    is_dir,
                    bytes: if is_dir { 0 } else { meta.len() },
                    modified: epoch_secs(meta.modified().ok()),
                });
                if found.len() >= limit {
                    found.sort_by(|a, b| {
                        b.is_dir
                            .cmp(&a.is_dir)
                            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                    });
                    return found;
                }
            }
            if is_dir {
                stack.push((path, depth + 1));
            }
        }
    }
    found.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn search_finds_nested_names_and_skips_hidden() {
        let temp = TempDir::new("search");
        let root = temp.path().join("root");
        fs::create_dir_all(root.join("deep/deeper")).unwrap();
        fs::write(root.join("Report Final.txt"), "x").unwrap();
        fs::write(root.join("deep/report-draft.md"), "y").unwrap();
        fs::write(root.join("deep/deeper/other.txt"), "z").unwrap();
        fs::write(root.join("deep/.hidden-report.txt"), "no").unwrap();
        fs::create_dir_all(root.join(".secret")).unwrap();
        fs::write(root.join(".secret/report.txt"), "no").unwrap();

        let hits = search(std::slice::from_ref(&root), "report", 10);
        let names: Vec<&str> = hits.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Report Final.txt", "report-draft.md"]);
        assert_eq!(search(&[root], "report", 1).len(), 1);
        assert!(search(&[], "report", 10).is_empty());
    }

    #[test]
    fn unique_names_never_collide() {
        let temp = TempDir::new("fsops-unique");
        let dir = temp.path();
        assert_eq!(unique_path(dir, "a.txt"), dir.join("a.txt"));
        fs::write(dir.join("a.txt"), "x").unwrap();
        assert_eq!(unique_path(dir, "a.txt"), dir.join("a (1).txt"));
        fs::write(dir.join("a (1).txt"), "x").unwrap();
        assert_eq!(unique_path(dir, "a.txt"), dir.join("a (2).txt"));
        fs::create_dir(dir.join("photos")).unwrap();
        assert_eq!(unique_path(dir, "photos"), dir.join("photos (1)"));
    }

    #[test]
    fn human_sizes_are_readable() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(1023), "1023 B");
        assert_eq!(human_size(1024), "1.0 KB");
        assert_eq!(human_size(1536), "1.5 KB");
        assert_eq!(human_size(10 * 1024 * 1024), "10 MB");
        assert_eq!(human_size(5 * 1024 * 1024 * 1024), "5.0 GB");
    }

    #[test]
    fn listing_puts_folders_first_and_sizes_folders_recursively() {
        let temp = TempDir::new("fsops-list");
        let dir = temp.path();
        fs::create_dir(dir.join("zdir")).unwrap();
        fs::create_dir(dir.join("adir")).unwrap();
        fs::write(dir.join("b.txt"), "12345").unwrap();
        fs::write(dir.join("A.txt"), "123").unwrap();
        fs::write(dir.join(".hidden"), "secret").unwrap();
        fs::write(dir.join("zdir/nested.txt"), [0u8; 100]).unwrap();
        fs::create_dir(dir.join("zdir/deep")).unwrap();
        fs::write(dir.join("zdir/deep/more.txt"), [0u8; 11]).unwrap();

        let entries = list_dir(dir).unwrap();
        let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["adir", "zdir", "A.txt", "b.txt"]);

        let zdir = entries.iter().find(|entry| entry.name == "zdir").unwrap();
        assert!(zdir.is_dir);
        assert_eq!(zdir.bytes, 111);
        let a = entries.iter().find(|entry| entry.name == "A.txt").unwrap();
        assert_eq!(a.bytes, 3);
        assert!(!a.is_dir);
    }

    #[test]
    fn shallow_listing_matches_the_deep_one_without_walking_folders() {
        let temp = TempDir::new("fsops-shallow");
        let dir = temp.path();
        fs::create_dir_all(dir.join("big/nested/deeper")).unwrap();
        fs::write(dir.join("big/nested/deeper/data.bin"), [7u8; 4096]).unwrap();
        fs::write(dir.join("big/top.txt"), [0u8; 128]).unwrap();
        fs::create_dir(dir.join("adir")).unwrap();
        fs::write(dir.join("small.txt"), "abc").unwrap();

        let deep = list_dir(dir).unwrap();
        let shallow = list_dir_shallow(dir).unwrap();
        let names = |entries: &[Entry]| -> Vec<String> {
            entries.iter().map(|entry| entry.name.clone()).collect()
        };
        assert_eq!(names(&deep), names(&shallow));
        assert_eq!(names(&deep), ["adir", "big", "small.txt"]);

        let bytes = |entries: &[Entry], name: &str| {
            entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap()
                .bytes
        };
        assert_eq!(bytes(&shallow, "big"), 0);
        assert_eq!(bytes(&deep, "big"), 4224);
        assert_eq!(bytes(&shallow, "small.txt"), 3);
        assert_eq!(bytes(&deep, "small.txt"), 3);
    }

    #[test]
    fn copying_keeps_both_versions_of_a_name() {
        let temp = TempDir::new("fsops-copy");
        let source = temp.path().join("source");
        let dest = temp.path().join("dest");
        fs::create_dir_all(source.join("album")).unwrap();
        fs::write(source.join("album/a.jpg"), "one").unwrap();
        fs::write(source.join("album/b.jpg"), "two").unwrap();

        let first = copy_into(&source.join("album"), &dest).unwrap();
        let second = copy_into(&source.join("album"), &dest).unwrap();
        assert_eq!(first, dest.join("album"));
        assert_eq!(second, dest.join("album (1)"));
        assert_eq!(fs::read_to_string(second.join("b.jpg")).unwrap(), "two");

        let file = source.join("album/a.jpg");
        let copied = copy_into(&file, &first).unwrap();
        assert_eq!(copied, first.join("a (1).jpg"));
        assert_eq!(fs::read_to_string(first.join("a.jpg")).unwrap(), "one");
        assert_eq!(fs::read_to_string(copied).unwrap(), "one");
    }
}
