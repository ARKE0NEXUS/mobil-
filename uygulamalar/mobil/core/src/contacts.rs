//! Contacts in one vCard 3.0 file (RFC 2426), so any other program can read them.

use crate::{files, phone};
use std::path::Path;
use std::{fs, io};

const FILE: &str = "contacts.vcf";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Contact {
    pub name: String,
    pub numbers: Vec<String>,
    /// Properties this program does not know (photo, address...), kept as they are
    other: Vec<String>,
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace(',', "\\,")
        .replace(';', "\\;")
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

impl Contact {
    pub fn new(name: &str, numbers: &[&str]) -> Self {
        Self {
            name: name.trim().to_string(),
            numbers: numbers.iter().map(ToString::to_string).collect(),
            other: Vec::new(),
        }
    }

    fn encode(&self) -> String {
        let name = escape(&self.name);
        let mut card = format!("BEGIN:VCARD\r\nVERSION:3.0\r\nFN:{name}\r\n");
        // N is mandatory in 3.0; the single name field goes to "given name"
        if !self.other.iter().any(|line| property(line) == "N") {
            card.push_str(&format!("N:;{name};;;\r\n"));
        }
        for number in &self.numbers {
            card.push_str(&format!("TEL;TYPE=CELL:{}\r\n", escape(number)));
        }
        for line in &self.other {
            card.push_str(line);
            card.push_str("\r\n");
        }
        card.push_str("END:VCARD\r\n");
        card
    }
}

/// "item1.TEL;TYPE=HOME:123" -> "TEL"
fn property(line: &str) -> String {
    let name = line.split([':', ';']).next().unwrap_or_default();
    name.rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase()
}

pub fn parse(text: &str) -> Vec<Contact> {
    // Long lines continue on the next line after one space or tab
    let unfolded = text
        .replace("\r\n", "\n")
        .replace("\n ", "")
        .replace("\n\t", "");
    let mut contacts = Vec::new();
    let mut current: Option<Contact> = None;
    for line in unfolded.lines() {
        let value = line.split_once(':').map_or("", |(_, value)| value);
        match (property(line).as_str(), current.as_mut()) {
            ("BEGIN", _) => current = Some(Contact::default()),
            ("END", _) => contacts.extend(
                current
                    .take()
                    .filter(|c| !c.name.is_empty() || !c.numbers.is_empty()),
            ),
            ("VERSION", _) | (_, None) => {}
            ("FN", Some(card)) => card.name = unescape(value),
            ("TEL", Some(card)) => {
                let number = unescape(value);
                card.numbers
                    .push(number.strip_prefix("tel:").unwrap_or(&number).to_string());
            }
            (_, Some(card)) => card.other.push(line.to_string()),
        }
    }
    contacts
}

pub fn load(dir: &Path) -> io::Result<Vec<Contact>> {
    match fs::read(dir.join(FILE)) {
        Ok(bytes) => Ok(parse(&String::from_utf8_lossy(&bytes))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// Saves in Turkish alphabetical order.
pub fn save(dir: &Path, contacts: &mut [Contact]) -> io::Result<()> {
    contacts.sort_by_cached_key(|contact| sort_key(&contact.name));
    let content: String = contacts.iter().map(Contact::encode).collect();
    files::replace(dir, FILE, content.as_bytes())
}

pub fn name_of<'a>(contacts: &'a [Contact], address: &str) -> Option<&'a str> {
    let key = phone::key(address);
    contacts
        .iter()
        .find(|contact| contact.numbers.iter().any(|n| phone::key(n) == key))
        .map(|contact| contact.name.as_str())
        .filter(|name| !name.is_empty())
}

/// Lower case with Turkish rules: I -> ı, İ -> i.
pub fn lowercase(text: &str) -> String {
    text.chars()
        .flat_map(|c| match c {
            'I' => 'ı'.to_lowercase(),
            'İ' => 'i'.to_lowercase(),
            other => other.to_lowercase(),
        })
        .collect()
}

fn sort_key(text: &str) -> Vec<u32> {
    // Twice the code point leaves a gap after each letter for its Turkish follower
    lowercase(text)
        .chars()
        .map(|c| match c {
            'ç' => u32::from('c') * 2 + 1,
            'ğ' => u32::from('g') * 2 + 1,
            'ı' => u32::from('h') * 2 + 1,
            'ö' => u32::from('o') * 2 + 1,
            'ş' => u32::from('s') * 2 + 1,
            'ü' => u32::from('u') * 2 + 1,
            other => u32::from(other) * 2,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreign_cards_keep_their_unknown_fields() {
        let text = "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Kişi;Örnek;;;\r\nFN:Örnek\r\n  Kişi\r\n\
            item1.TEL;type=HOME:+90 555 000 00 00\r\ntel;value=uri:tel:112\r\n\
            NOTE:a\\, b\r\nEND:VCARD\r\nBEGIN:VCARD\nEND:VCARD\nFN:outside\n";
        let contacts = parse(text);
        assert_eq!(contacts.len(), 1);
        assert_eq!(contacts[0].name, "Örnek Kişi");
        assert_eq!(contacts[0].numbers, ["+90 555 000 00 00", "112"]);
        assert_eq!(contacts[0].other, ["N:Kişi;Örnek;;;", "NOTE:a\\, b"]);
        assert_eq!(parse(&contacts[0].encode()), contacts);
    }

    #[test]
    fn special_characters_survive() {
        let contact = Contact::new("A;B, C\\n", &["*123#"]);
        assert_eq!(parse(&contact.encode())[0].name, "A;B, C\\n");
    }

    #[test]
    fn finds_names_by_any_spelling() {
        let contacts = [Contact::new("Örnek", &["0555 000 00 00"])];
        assert_eq!(name_of(&contacts, "+905550000000"), Some("Örnek"));
        assert_eq!(name_of(&contacts, "+905550000001"), None);
    }

    #[test]
    fn sorts_like_a_turkish_dictionary() {
        let mut names = [
            "Zeki", "Şule", "Sibel", "İpek", "Işık", "Hale", "Çağla", "Cem",
        ];
        names.sort_by_cached_key(|name| sort_key(name));
        assert_eq!(
            names,
            ["Cem", "Çağla", "Hale", "Işık", "İpek", "Sibel", "Şule", "Zeki"]
        );
    }
}
