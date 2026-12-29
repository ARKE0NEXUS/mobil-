//! Diagnostics text the user can read and share. Contains no personal data.

use crate::device::{format_gb, DeviceInfo};
use std::process::Command;

/// Unit names from `systemctl --failed --plain --no-legend`.
pub fn failed_units(listing: &str) -> Vec<String> {
    listing
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|unit| unit.contains('.'))
        .map(str::to_string)
        .collect()
}

pub fn build(info: &DeviceInfo, failed: Option<&[String]>) -> String {
    let failed = match failed {
        None => "unknown".to_string(),
        Some([]) => "none".to_string(),
        Some(units) => units.join(", "),
    };
    format!(
        "system    {} {}\nmodel     {}\nkernel    {}\nmemory    {}\nstorage   {} / {}\nroot      {}\nfailed    {}\n",
        info.os_name,
        info.os_version,
        info.model,
        info.kernel,
        format_gb(info.memory_bytes, false),
        format_gb(info.storage_free, false),
        format_gb(info.storage_total, false),
        if info.root_read_only { "read-only image" } else { "writable" },
        failed
    )
}

pub fn collect(info: &DeviceInfo) -> String {
    let failed = Command::new("systemctl")
        .args(["--failed", "--plain", "--no-legend"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| failed_units(&String::from_utf8_lossy(&out.stdout)));
    build(info, failed.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_failed_units() {
        let text = "foo.service loaded failed failed Foo\nbar.mount loaded failed failed Bar\n\n";
        assert_eq!(failed_units(text), ["foo.service", "bar.mount"]);
        assert!(failed_units("").is_empty());
    }

    #[test]
    fn distinguishes_unknown_from_none() {
        let info = DeviceInfo::default();
        assert!(build(&info, None).contains("failed    unknown"));
        assert!(build(&info, Some(&[])).contains("failed    none"));
    }
}
