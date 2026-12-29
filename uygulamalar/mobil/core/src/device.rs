//! Read-only facts about the running system.

use std::fs;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceInfo {
    pub os_name: String,
    pub os_version: String,
    pub model: String,
    pub kernel: String,
    pub memory_bytes: u64,
    pub storage_total: u64,
    pub storage_free: u64,
    /// The root file system is an image that cannot be modified in place
    pub root_read_only: bool,
}

fn read(path: &str) -> String {
    fs::read_to_string(path)
        .map(|text| {
            text.trim_matches(|c: char| c == '\0' || c.is_whitespace())
                .to_string()
        })
        .unwrap_or_default()
}

pub fn os_release_field(content: &str, key: &str) -> Option<String> {
    content.lines().find_map(|line| {
        let value = line.trim().strip_prefix(key)?.strip_prefix('=')?;
        Some(value.trim_matches(['"', '\'']).to_string())
    })
}

pub fn mem_total(meminfo: &str) -> Option<u64> {
    let line = meminfo.lines().find(|l| l.starts_with("MemTotal:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    kib.checked_mul(1024)
}

/// True when the topmost mount on `/` is an EROFS or squashfs image.
pub fn is_image_root(mounts: &str) -> bool {
    mounts
        .lines()
        .filter_map(|line| {
            let mut fields = line.split(' ');
            let target = fields.nth(1)?;
            Some((target, fields.next()?))
        })
        .rfind(|(target, _)| *target == "/")
        .is_some_and(|(_, fstype)| matches!(fstype, "erofs" | "squashfs"))
}

/// "5.6 GB", or "5,6 GB" for locales with a decimal comma.
pub fn format_gb(bytes: u64, decimal_comma: bool) -> String {
    let text = format!("{:.1} GB", bytes as f64 / 1024f64.powi(3));
    if decimal_comma {
        text.replace('.', ",")
    } else {
        text
    }
}

#[cfg(unix)]
fn storage(path: &str) -> (u64, u64) {
    rustix::fs::statvfs(path)
        .map(|s| {
            (
                s.f_blocks.saturating_mul(s.f_frsize),
                s.f_bavail.saturating_mul(s.f_frsize),
            )
        })
        .unwrap_or_default()
}

#[cfg(not(unix))]
fn storage(_path: &str) -> (u64, u64) {
    (0, 0)
}

pub fn collect() -> DeviceInfo {
    let release = read("/etc/os-release");
    let model = ["/proc/device-tree/model", "/sys/class/dmi/id/product_name"]
        .iter()
        .map(|path| read(path))
        .find(|model| !model.is_empty())
        .unwrap_or_default();
    // User data lives on /data; the root image is always full by design
    let (storage_total, storage_free) = storage("/data");
    DeviceInfo {
        os_name: os_release_field(&release, "NAME").unwrap_or_default(),
        os_version: os_release_field(&release, "VERSION_ID").unwrap_or_default(),
        model,
        kernel: read("/proc/sys/kernel/osrelease"),
        memory_bytes: mem_total(&read("/proc/meminfo")).unwrap_or_default(),
        storage_total,
        storage_free,
        root_read_only: is_image_root(&read("/proc/self/mounts")),
    }
}

/// Login name for a numeric user id, from `/etc/passwd` content.
pub fn user_name(passwd: &str, uid: u32) -> Option<String> {
    passwd.lines().find_map(|line| {
        let mut fields = line.split(':');
        let name = fields.next().filter(|n| !n.is_empty())?;
        (fields.nth(1)?.parse() == Ok(uid)).then(|| name.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_os_release_fields() {
        let text = "ID=mobil\nNAME=\"Mobil İşletim Sistemi\"\nVERSION_ID=0.1\n";
        assert_eq!(
            os_release_field(text, "NAME").as_deref(),
            Some("Mobil İşletim Sistemi")
        );
        assert_eq!(os_release_field(text, "VERSION_ID").as_deref(), Some("0.1"));
        assert_eq!(os_release_field(text, "VERSION"), None);
    }

    #[test]
    fn formats_memory() {
        let bytes = mem_total("MemTotal:        5872025 kB\nMemFree: 1 kB\n").unwrap();
        assert_eq!(format_gb(bytes, true), "5,6 GB");
        assert_eq!(format_gb(bytes, false), "5.6 GB");
        assert_eq!(mem_total("nonsense"), None);
    }

    #[test]
    fn last_root_mount_wins() {
        assert!(is_image_root(
            "/dev/root / erofs ro 0 0\nproc /proc proc rw 0 0\n"
        ));
        assert!(!is_image_root(
            "/dev/root / erofs ro 0 0\n/dev/sda1 / ext4 rw 0 0\n"
        ));
        assert!(!is_image_root(""));
    }

    #[test]
    fn finds_user_by_id() {
        let passwd = "root:x:0:0:root:/root:/bin/sh\nmobil:x:1000:1000::/home/mobil:/bin/sh\n";
        assert_eq!(user_name(passwd, 1000).as_deref(), Some("mobil"));
        assert_eq!(user_name(passwd, 1001), None);
        assert_eq!(user_name("broken\n:x:5:\n", 5), None);
    }
}
