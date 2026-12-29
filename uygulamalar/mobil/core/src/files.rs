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
