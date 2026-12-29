//! Emergency card shown on the lock screen without unlocking the phone.
//! Plain `key=value` lines, read by the shell's lock screen as well.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::{fs, io};

const MAX_FIELD: usize = 160;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmergencyCard {
    pub name: String,
    pub blood_type: String,
    pub allergies: String,
    pub medications: String,
    pub notes: String,
    pub contact_name: String,
    pub contact_phone: String,
}

fn clean(value: &str, max: usize) -> String {
    let text: String = value
        .chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect();
    text.trim().to_string()
}

pub fn decode(content: &str) -> EmergencyCard {
    let mut card = EmergencyCard::default();
    for line in content.lines().take(64) {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = clean(value, MAX_FIELD);
        match key.trim() {
            "name" => card.name = value,
            "blood_type" => card.blood_type = clean(&value, 24),
            "allergies" => card.allergies = value,
            "medications" => card.medications = value,
            "notes" => card.notes = value,
            "contact" => {
                if let Some((name, phone)) = value.split_once('|') {
                    card.contact_name = clean(name, 64);
                    card.contact_phone = clean(phone, 32);
                }
            }
            _ => {}
        }
    }
    card
}

pub fn encode(card: &EmergencyCard) -> String {
    let mut out = String::new();
    let mut line = |key: &str, value: String| {
        if !value.is_empty() {
            out.push_str(&format!("{key}={value}\n"));
        }
    };
    line("name", clean(&card.name, MAX_FIELD));
    line("blood_type", clean(&card.blood_type, 24));
    line("allergies", clean(&card.allergies, MAX_FIELD));
    line("medications", clean(&card.medications, MAX_FIELD));
    line("notes", clean(&card.notes, MAX_FIELD));
    let name = clean(&card.contact_name, 64).replace('|', "/");
    let phone = clean(&card.contact_phone, 32).replace('|', "");
    if !phone.is_empty() {
        line("contact", format!("{name}|{phone}"));
    }
    out
}

/// `$XDG_CONFIG_HOME/mobil`, falling back to `~/.config/mobil`.
pub fn config_dir() -> Option<PathBuf> {
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    absolute("XDG_CONFIG_HOME")
        .or_else(|| absolute("HOME").map(|home| home.join(".config")))
        .map(|dir| dir.join("mobil"))
}

pub fn load(dir: &Path) -> EmergencyCard {
    fs::read_to_string(dir.join("emergency.conf"))
        .map(|text| decode(&text))
        .unwrap_or_default()
}

/// Replaces the card atomically; health data is readable by the owner only.
pub fn save(dir: &Path, card: &EmergencyCard) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let target = dir.join("emergency.conf");
    let temporary = dir.join(".emergency.conf.new");
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&temporary)?;
    file.write_all(encode(card).as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(temporary, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> EmergencyCard {
        EmergencyCard {
            name: "Ayşe Yılmaz".into(),
            blood_type: "0 Rh-".into(),
            allergies: "Penisilin".into(),
            contact_name: "Veli".into(),
            contact_phone: "+90 555 000 00 00".into(),
            ..Default::default()
        }
    }

    #[test]
    fn round_trip() {
        assert_eq!(decode(&encode(&sample())), sample());
        assert_eq!(encode(&EmergencyCard::default()), "");
    }

    #[test]
    fn values_cannot_inject_lines() {
        let card = EmergencyCard {
            name: "A\nnotes=fake".into(),
            contact_name: "a|b".into(),
            contact_phone: "1|2".into(),
            ..Default::default()
        };
        assert_eq!(encode(&card), "name=Anotes=fake\ncontact=a/b|12\n");
    }

    #[test]
    fn saves_and_replaces() {
        let dir = std::env::temp_dir().join(format!("mobil-card-{}", std::process::id()));
        save(&dir, &sample()).unwrap();
        save(
            &dir,
            &EmergencyCard {
                name: "B".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(load(&dir).name, "B");
        assert_eq!(load(&dir).blood_type, "");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.join("emergency.conf"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
