//! SIM cards this phone has seen: the name the user gave each one, and which one
//! calls and messages use. The telephony service is the only writer.

use crate::files;
use crate::history::{escape, unescape};
use std::path::Path;
use std::{fs, io};

const FILE: &str = "sims.tsv";
const MAX_NAME: usize = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Calls,
    Messages,
}

impl Purpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Calls => "calls",
            Self::Messages => "messages",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Self::Calls, Self::Messages]
            .into_iter()
            .find(|purpose| purpose.as_str() == name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// Number printed on the card (ICCID); it moves with the card between slots
    pub id: String,
    /// Slot the card was last seen in, from 1
    pub slot: u32,
    /// Empty until the user names the card
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sims {
    pub cards: Vec<Card>,
    calls: String,
    messages: String,
}

impl Sims {
    pub fn load(dir: &Path) -> io::Result<Self> {
        let bytes = match fs::read(dir.join(FILE)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        let mut sims = Self::default();
        for line in String::from_utf8_lossy(&bytes).lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields[..] {
                ["card", id, slot, name] => {
                    if let Ok(slot) = slot.parse() {
                        sims.cards.push(Card {
                            id: unescape(id),
                            slot,
                            name: unescape(name),
                        });
                    }
                }
                [purpose, id] => {
                    if let Some(purpose) = Purpose::parse(purpose) {
                        sims.set_preferred(purpose, &unescape(id));
                    }
                }
                _ => {}
            }
        }
        Ok(sims)
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let mut content = String::new();
        for card in &self.cards {
            let (id, name) = (escape(&card.id), escape(&card.name));
            content += &format!("card\t{id}\t{}\t{name}\n", card.slot);
        }
        for purpose in [Purpose::Calls, Purpose::Messages] {
            let id = escape(self.preferred(purpose));
            content += &format!("{}\t{id}\n", purpose.as_str());
        }
        files::replace(dir, FILE, content.as_bytes())
    }

    /// Notes where a card is now; returns whether that is news.
    pub fn saw(&mut self, id: &str, slot: u32) -> bool {
        match self.cards.iter_mut().find(|card| card.id == id) {
            Some(card) if card.slot == slot => false,
            Some(card) => {
                card.slot = slot;
                true
            }
            None => {
                self.cards.push(Card {
                    id: id.into(),
                    slot,
                    name: String::new(),
                });
                true
            }
        }
    }

    /// An empty name brings the automatic one back. False for an unknown card.
    pub fn rename(&mut self, id: &str, name: &str) -> bool {
        let Some(card) = self.cards.iter_mut().find(|card| card.id == id) else {
            return false;
        };
        card.name = name.trim().chars().take(MAX_NAME).collect();
        true
    }

    /// Empty when the user has not decided.
    pub fn preferred(&self, purpose: Purpose) -> &str {
        match purpose {
            Purpose::Calls => &self.calls,
            Purpose::Messages => &self.messages,
        }
    }

    pub fn set_preferred(&mut self, purpose: Purpose, id: &str) {
        match purpose {
            Purpose::Calls => self.calls = id.into(),
            Purpose::Messages => self.messages = id.into(),
        }
    }

    /// The user's name for the card, else "SIM 1".
    pub fn label(&self, id: &str, slot: u32) -> String {
        self.cards
            .iter()
            .find(|card| card.id == id && !card.name.is_empty())
            .map_or_else(|| format!("SIM {slot}"), |card| card.name.clone())
    }

    /// Label for a past call or message; `None` while the phone has only known one card.
    pub fn past_label(&self, id: &str) -> Option<String> {
        let card = self.cards.iter().find(|card| card.id == id)?;
        (self.cards.len() > 1).then(|| self.label(id, card.slot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_choices_survive_storage() {
        let dir = std::env::temp_dir().join(format!("mobil-sims-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(Sims::load(&dir).unwrap(), Sims::default());

        let mut sims = Sims::default();
        assert!(sims.saw("8990A", 1));
        assert!(!sims.saw("8990A", 1));
        assert_eq!(sims.past_label("8990A"), None);
        assert!(sims.saw("8990B", 2));
        assert!(sims.rename("8990B", "  İş\thattı "));
        assert!(!sims.rename("8990C", "x"));
        sims.set_preferred(Purpose::Messages, "8990B");
        sims.save(&dir).unwrap();

        let loaded = Sims::load(&dir).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(loaded, sims);
        assert_eq!(loaded.preferred(Purpose::Calls), "");
        assert_eq!(loaded.preferred(Purpose::Messages), "8990B");
        assert_eq!(loaded.past_label("8990A").unwrap(), "SIM 1");
        assert_eq!(loaded.past_label("8990B").unwrap(), "İş\thattı");
        assert_eq!(loaded.past_label(""), None);
    }

    #[test]
    fn a_card_keeps_its_name_in_the_other_slot() {
        let mut sims = Sims::default();
        sims.saw("8990A", 1);
        sims.rename("8990A", "Ev");
        assert!(sims.saw("8990A", 2));
        assert_eq!(sims.label("8990A", 2), "Ev");
        sims.rename("8990A", " ");
        assert_eq!(sims.label("8990A", 2), "SIM 2");
        sims.rename("8990A", &"ğ".repeat(99));
        assert_eq!(sims.label("8990A", 2).chars().count(), MAX_NAME);
    }
}
