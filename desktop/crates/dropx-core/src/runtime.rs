//! The copyparty server script and the Android APK, embedded in the binary
//! and written out to `~/.dropx/runtime` on first use.

use std::fs;
use std::path::{Path, PathBuf};

use crate::Result;
use crate::config::Paths;

pub const COPYPARTY_SFX: &[u8] =
    include_bytes!("../../../../third_party/copyparty/copyparty-sfx.py");
pub const APK: &[u8] = include_bytes!("../../../../dropx.apk");

/// Writes the copyparty SFX to disk once and makes it executable.
pub fn copyparty_script(paths: &Paths) -> Result<PathBuf> {
    extract(paths, "copyparty-sfx.py", COPYPARTY_SFX, true)
}

/// Writes the bundled APK to disk once.
pub fn apk_file(paths: &Paths) -> Result<PathBuf> {
    extract(paths, "dropx.apk", APK, false)
}

fn extract(paths: &Paths, name: &str, bytes: &[u8], executable: bool) -> Result<PathBuf> {
    let dir = paths.runtime_dir();
    fs::create_dir_all(&dir)?;
    let target = dir.join(name);
    if is_current(&target, bytes) {
        return Ok(target);
    }
    let temporary = dir.join(format!(".{name}.tmp-{}", std::process::id()));
    fs::write(&temporary, bytes)?;
    if executable {
        set_executable(&temporary)?;
    }
    fs::rename(&temporary, &target)?;
    Ok(target)
}

fn is_current(path: &Path, bytes: &[u8]) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if meta.len() != bytes.len() as u64 {
        return false;
    }
    match fs::read(path) {
        Ok(existing) => fnv1a(&existing) == fnv1a(bytes),
        Err(_) => false,
    }
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> Result<()> {
    Ok(())
}

/// FNV-1a: a cheap content fingerprint, enough to notice a truncated or
/// modified extraction.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn extraction_is_idempotent_and_repairs_damage() {
        let temp = TempDir::new("runtime");
        let paths = temp.paths();

        let first = copyparty_script(&paths).unwrap();
        assert!(first.is_file());
        assert_eq!(fs::read(&first).unwrap(), COPYPARTY_SFX);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&first).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }

        let second = copyparty_script(&paths).unwrap();
        assert_eq!(first, second);
        assert_eq!(fs::read(&second).unwrap(), COPYPARTY_SFX);

        fs::write(&first, b"truncated").unwrap();
        let repaired = copyparty_script(&paths).unwrap();
        assert_eq!(fs::read(&repaired).unwrap(), COPYPARTY_SFX);

        let apk = apk_file(&paths).unwrap();
        assert_eq!(fs::read(&apk).unwrap(), APK);
        assert!(apk.starts_with(paths.runtime_dir()));
    }

    #[test]
    fn the_fingerprint_notices_changes() {
        assert_eq!(fnv1a(b"same"), fnv1a(b"same"));
        assert_ne!(fnv1a(b"same"), fnv1a(b"other"));
    }
}
