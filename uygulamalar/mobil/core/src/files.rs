//! Private per-user files: only the owner can read them.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

fn private(options: &mut OpenOptions) -> &mut OpenOptions {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(options, 0o600);
    options
}

/// `$<variable>/mobil`, falling back to `~/<fallback>/mobil`.
pub fn user_dir(variable: &str, fallback: &str) -> Option<PathBuf> {
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    absolute(variable)
        .or_else(|| absolute("HOME").map(|home| home.join(fallback)))
        .map(|dir| dir.join("mobil"))
}

/// A folder such as `DOCUMENTS` in the content of `user-dirs.dirs`.
fn folder_in(settings: &str, home: &Path, name: &str) -> Option<PathBuf> {
    let start = format!("XDG_{name}_DIR=\"");
    let value = settings
        .lines()
        .find_map(|line| line.trim().strip_prefix(start.as_str()))?
        .strip_suffix('"')?;
    match value.strip_prefix("$HOME/") {
        Some(inside) => Some(home.join(inside)),
        None => Some(PathBuf::from(value)).filter(|path| path.is_absolute()),
    }
}

/// The user's own folder for `DOCUMENTS` or `DOWNLOAD`, whatever its name is in their
/// language; `fallback` when nothing is set.
pub fn user_folder(name: &str, fallback: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    let settings = fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    Some(folder_in(&settings, &home, name).unwrap_or_else(|| home.join(fallback)))
}

/// Replaces a file in one step, so a power cut leaves the old or the new content.
pub fn replace(dir: &Path, name: &str, content: &[u8]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let temporary = dir.join(format!(".{name}.new"));
    let mut file =
        private(OpenOptions::new().write(true).create(true).truncate(true)).open(&temporary)?;
    file.write_all(content)?;
    file.sync_all()?;
    drop(file);
    fs::rename(temporary, dir.join(name))
}

/// Adds one record and waits until it is on disk.
pub fn append(dir: &Path, name: &str, record: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut file: File =
        private(OpenOptions::new().append(true).create(true)).open(dir.join(name))?;
    file.write_all(record.as_bytes())?;
    file.sync_data()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_have_the_name_the_user_sees() {
        let settings = "# comment\nXDG_DOWNLOAD_DIR=\"$HOME/İndirilenler\"\nXDG_DOCUMENTS_DIR=\"/data/b\"\nXDG_MUSIC_DIR=\"x\"\n";
        let home = Path::new("/home/a");
        let folder = |name| folder_in(settings, home, name);
        assert_eq!(folder("DOWNLOAD"), Some(home.join("İndirilenler")));
        assert_eq!(folder("MUSIC"), None);
        assert_eq!(folder("VIDEOS"), None);
        #[cfg(unix)]
        assert_eq!(folder("DOCUMENTS"), Some(PathBuf::from("/data/b")));
    }
}
