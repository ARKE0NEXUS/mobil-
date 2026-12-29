//! Ready messages for declined calls. The telephony service is the only writer.

use crate::files;
use crate::history::{escape, unescape};
use std::path::Path;
use std::{fs, io};

const FILE: &str = "replies.tsv";
pub const COUNT: usize = 4;
/// They are chosen in a hurry, so they have to be readable at a glance
pub const MAX_CHARS: usize = 100;

const ENGLISH: [&str; COUNT] = [
    "I can't talk now. I'll call back.",
    "I'm on my way.",
    "I'm in a meeting.",
    "Please send me a message.",
];
const TURKISH: [&str; COUNT] = [
    "Konuşamıyorum, sonra ararım.",
    "Yoldayım.",
    "Toplantıdayım.",
    "Lütfen mesaj yaz.",
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Replies {
    /// Empty where the user kept the original text
    own: [String; COUNT],
}

impl Replies {
    pub fn load(dir: &Path) -> io::Result<Self> {
        let bytes = match fs::read(dir.join(FILE)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        let mut replies = Self::default();
        for line in String::from_utf8_lossy(&bytes).lines() {
            if let Some((index, text)) = line.split_once('\t') {
                replies.set(index.parse().unwrap_or(COUNT), &unescape(text));
            }
        }
        Ok(replies)
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let own = self.own.iter().enumerate();
        let content: String = own
            .filter(|(_, text)| !text.is_empty())
            .map(|(index, text)| format!("{index}\t{}\n", escape(text)))
            .collect();
        files::replace(dir, FILE, content.as_bytes())
    }

    /// An empty text brings the original one back. False when the text is too long
    /// or there is no such message.
    pub fn set(&mut self, index: usize, text: &str) -> bool {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if index >= COUNT || text.chars().count() > MAX_CHARS {
            return false;
        }
        // An original text follows the language of the phone
        let original = text == ENGLISH[index] || text == TURKISH[index];
        self.own[index] = if original { String::new() } else { text };
        true
    }

    pub fn texts(&self, turkish: bool) -> Vec<String> {
        let originals = if turkish { TURKISH } else { ENGLISH };
        let pairs = self.own.iter().zip(originals);
        pairs
            .map(|(own, original)| if own.is_empty() { original } else { own }.to_string())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_texts_survive_and_originals_come_back() {
        let dir = std::env::temp_dir().join(format!("mobil-replies-{}", std::process::id()));
        let mut replies = Replies::load(&dir).unwrap();
        assert_eq!(replies.texts(true), TURKISH);
        assert!(replies.set(1, "  Dersteyim,\n5 dakika\tsonra "));
        assert!(replies.set(2, "I'm in a meeting."));
        replies.save(&dir).unwrap();

        let mut replies = Replies::load(&dir).unwrap();
        assert_eq!(replies.texts(true)[1], "Dersteyim, 5 dakika sonra");
        assert_eq!(replies.texts(true)[2], "Toplantıdayım.");
        assert_eq!(replies.texts(false)[0], ENGLISH[0]);
        assert!(replies.set(1, " "));
        assert_eq!(replies.texts(false), ENGLISH);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unusable_changes_are_refused() {
        let mut replies = Replies::default();
        assert!(!replies.set(COUNT, "x"));
        assert!(!replies.set(0, &"ş".repeat(MAX_CHARS + 1)));
        assert!(replies.set(0, &"ş".repeat(MAX_CHARS)));
    }
}
