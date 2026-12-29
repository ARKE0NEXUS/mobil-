//! Phone number rules: what may be dialled, and which numbers are the same.

/// 112 answers every emergency in Turkey; the older numbers still reach it.
/// 112 and 911 are emergency numbers on every GSM network (3GPP TS 22.101).
const EMERGENCY: [&str; 6] = ["112", "911", "110", "155", "156", "177"];
const MAX_LEN: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dial {
    Emergency(String),
    /// Network code such as `*123#`; sent as USSD, not as a call
    Ussd(String),
    Call(String),
}

/// Removes the punctuation people type or paste; `None` when anything else is left.
pub fn normalize(input: &str) -> Option<String> {
    let number: String = input
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '(' | ')' | '.' | '/' | '\u{a0}'))
        .collect();
    let rest = number.strip_prefix('+').unwrap_or(&number);
    let valid = !rest.is_empty()
        && number.len() <= MAX_LEN
        && rest
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '*' | '#'));
    valid.then_some(number)
}

pub fn is_emergency(input: &str) -> bool {
    normalize(input).is_some_and(|number| EMERGENCY.contains(&number.as_str()))
}

pub fn dial_target(input: &str) -> Option<Dial> {
    let number = normalize(input)?;
    if EMERGENCY.contains(&number.as_str()) {
        return Some(Dial::Emergency(number));
    }
    if number.starts_with(['*', '#']) {
        return number.ends_with('#').then_some(Dial::Ussd(number));
    }
    // '*' and '#' inside a number are touch tones, not part of an address
    let digits = number.strip_prefix('+').unwrap_or(&number);
    digits
        .chars()
        .all(|c| c.is_ascii_digit())
        .then_some(Dial::Call(number))
}

/// Hidden callers, emergency services and short numbers cannot receive a message.
pub fn can_receive_message(number: &str) -> bool {
    const SHORTEST: usize = 7;
    let digits = number.chars().filter(char::is_ascii_digit).count();
    digits >= SHORTEST && matches!(dial_target(number), Some(Dial::Call(_)))
}

/// Turkish national number without prefix ("5550000000"), if it is one.
fn national(number: &str) -> Option<&str> {
    let rest = ["+90", "0090", "0"]
        .iter()
        .find_map(|prefix| number.strip_prefix(prefix))
        .unwrap_or(number);
    let valid = rest.len() == 10
        && rest.starts_with(['2', '3', '4', '5', '8'])
        && rest.chars().all(|c| c.is_ascii_digit());
    valid.then_some(rest)
}

/// One key for all spellings of a number. Alphanumeric senders ("BANKA") stay as they are.
pub fn key(address: &str) -> String {
    let number = normalize(address).unwrap_or_else(|| address.trim().to_string());
    match national(&number) {
        Some(rest) => format!("+90{rest}"),
        None => number
            .strip_prefix("00")
            .map_or_else(|| number.clone(), |rest| format!("+{rest}")),
    }
}

/// "0555 000 00 00" for Turkish numbers; everything else as received.
pub fn display(address: &str) -> String {
    let number = normalize(address).unwrap_or_else(|| address.trim().to_string());
    match national(&number) {
        Some(n) => format!("0{} {} {} {}", &n[..3], &n[3..6], &n[6..8], &n[8..]),
        None => number,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emergency_numbers_win_over_everything() {
        for input in ["112", "1 1 2", "911", "155"] {
            assert!(is_emergency(input), "{input}");
            assert!(
                matches!(dial_target(input), Some(Dial::Emergency(_))),
                "{input}"
            );
        }
        for input in ["1120", "+112", "0112", ""] {
            assert!(!is_emergency(input), "{input}");
        }
    }

    #[test]
    fn network_codes_are_not_calls() {
        assert_eq!(dial_target("*123#"), Some(Dial::Ussd("*123#".into())));
        assert_eq!(dial_target("#31#"), Some(Dial::Ussd("#31#".into())));
        assert_eq!(dial_target("*123"), None);
        assert_eq!(dial_target("0555*1"), None);
    }

    #[test]
    fn cleans_pasted_numbers() {
        assert_eq!(
            dial_target("+90 (555) 000-00 00"),
            Some(Dial::Call("+905550000000".into()))
        );
        assert_eq!(normalize("tel:0555"), None);
        assert_eq!(normalize("05+55"), None);
        assert_eq!(normalize("+"), None);
        assert_eq!(normalize(&"1".repeat(41)), None);
        assert_eq!(normalize("٠٥٥٥"), None);
    }

    #[test]
    fn spellings_share_one_key() {
        for spelling in [
            "05550000000",
            "+905550000000",
            "00905550000000",
            "555 000 00 00",
        ] {
            assert_eq!(key(spelling), "+905550000000", "{spelling}");
            assert_eq!(display(spelling), "0555 000 00 00", "{spelling}");
        }
        assert_eq!(key("0044 20 7946 0000"), "+442079460000");
        assert_eq!(key("BANKA"), "BANKA");
        assert_eq!(display("4440000"), "4440000");
    }
}
