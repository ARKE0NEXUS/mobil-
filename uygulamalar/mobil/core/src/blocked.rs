//! Numbers whose calls and messages stay silent. The telephony service is the only writer.

use crate::history::{escape, unescape};
use crate::{files, phone};
use std::path::Path;
use std::{fs, io};

const FILE: &str = "blocked.tsv";
/// "0*" or "05*" would silence half the country
const MIN_START: usize = 3;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Blocked {
    /// Number keys, or the start of keys followed by `*`
    pub entries: Vec<String>,
    /// Calls that do not show their number
    pub hidden: bool,
}

/// The stored form of what the user typed; `None` when it must not be blocked.
fn entry(input: &str) -> Option<String> {
    let input = input.trim();
    let Some(start) = input.strip_suffix('*') else {
        let usable = !input.is_empty() && !phone::is_emergency(input);
        return usable.then(|| phone::key(input));
    };
    let start = phone::normalize(start)?;
    let digits = start.strip_prefix('+').unwrap_or(&start);
    if digits.len() < MIN_START || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    // The same spelling as in `phone::key`
    let key = if let Some(rest) = start.strip_prefix("00") {
        format!("+{rest}")
    } else if let Some(rest) = start.strip_prefix('0') {
        format!("+90{rest}")
    } else {
        start
    };
    Some(format!("{key}*"))
}

/// "0850*" and "0555 000 00 00" instead of the stored form.
pub fn display(entry: &str) -> String {
    match entry.strip_prefix("+90") {
        Some(rest) if entry.ends_with('*') => format!("0{rest}"),
        _ if entry.ends_with('*') => entry.into(),
        _ => phone::display(entry),
    }
}

impl Blocked {
    pub fn load(dir: &Path) -> io::Result<Self> {
        let bytes = match fs::read(dir.join(FILE)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        let mut blocked = Self::default();
        for line in String::from_utf8_lossy(&bytes).lines() {
            match line.split_once('\t') {
                Some(("number", entry)) => blocked.entries.push(unescape(entry)),
                None if line == "hidden" => blocked.hidden = true,
                _ => {}
            }
        }
        Ok(blocked)
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let mut content = String::new();
        if self.hidden {
            content += "hidden\n";
        }
        for entry in &self.entries {
            content += &format!("number\t{}\n", escape(entry));
        }
        files::replace(dir, FILE, content.as_bytes())
    }

    /// A number, a sender name, or the start of numbers such as `0850*`. False when
    /// it cannot be blocked: nothing usable, or an emergency number.
    pub fn add(&mut self, input: &str) -> bool {
        let Some(entry) = entry(input) else {
            return false;
        };
        if !self.entries.contains(&entry) {
            self.entries.push(entry);
        }
        true
    }

    pub fn remove(&mut self, input: &str) {
        let entry = entry(input);
        self.entries.retain(|known| Some(known) != entry.as_ref());
    }

    /// `known`: the address is in the contacts, which only a full number overrules.
    pub fn matches(&self, address: &str, known: bool) -> bool {
        if address.is_empty() {
            return self.hidden;
        }
        if phone::is_emergency(address) {
            return false;
        }
        let key = phone::key(address);
        self.entries
            .iter()
            .any(|entry| match entry.strip_suffix('*') {
                Some(start) => !known && key.starts_with(start),
                None => *entry == key,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_spelling_of_a_number_is_blocked() {
        let mut blocked = Blocked::default();
        assert!(blocked.add("0555 000 00 00"));
        assert!(blocked.add("+905550000000"));
        assert!(blocked.add("BANKA"));
        assert_eq!(blocked.entries.len(), 2);
        assert!(blocked.matches("05550000000", false));
        assert!(blocked.matches("+905550000000", true));
        assert!(blocked.matches("BANKA", false));
        assert!(!blocked.matches("05550000001", false));
        blocked.remove("+90 555 000 00 00");
        assert!(!blocked.matches("05550000000", false));
    }

    #[test]
    fn a_start_spares_the_contacts() {
        for start in ["0850*", "+90850*", "0090 850 *"] {
            let mut blocked = Blocked::default();
            assert!(blocked.add(start), "{start}");
            assert_eq!(display(&blocked.entries[0]), "0850*");
            assert!(blocked.matches("08500000000", false));
            assert!(blocked.matches("+908500000000", false));
            assert!(!blocked.matches("+908500000000", true));
            assert!(!blocked.matches("05550000000", false));
            blocked.remove("0850*");
            assert_eq!(blocked, Blocked::default());
        }
        let mut blocked = Blocked::default();
        assert!(blocked.add("444*"));
        assert!(blocked.matches("4440000", false));
    }

    #[test]
    fn emergency_numbers_always_get_through() {
        let mut blocked = Blocked::default();
        for input in ["112", "155", "", " ", "*", "0*", "05*", "0 8a*", "+90*"] {
            assert!(!blocked.add(input), "{input}");
        }
        assert!(blocked.add("112*"));
        assert!(!blocked.matches("112", false));
    }

    #[test]
    fn the_list_survives_storage() {
        let dir = std::env::temp_dir().join(format!("mobil-blocked-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(Blocked::load(&dir).unwrap(), Blocked::default());
        let mut blocked = Blocked {
            hidden: true,
            ..Default::default()
        };
        assert!(!Blocked::default().matches("", false));
        assert!(blocked.matches("", false));
        blocked.add("Garip\tAd");
        blocked.add("0850*");
        blocked.save(&dir).unwrap();
        let loaded = Blocked::load(&dir).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(loaded, blocked);
    }
}
