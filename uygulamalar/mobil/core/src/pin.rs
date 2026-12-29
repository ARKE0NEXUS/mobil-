//! Lock screen PIN rules.

/// PIN set in every freshly installed image; the welcome guide forces a change.
pub const FACTORY_PIN: &str = "147147";

pub const MIN_LEN: usize = 6;
pub const MAX_LEN: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinError {
    NotDigits,
    Length,
    TooSimple,
}

/// Accepts 6-12 digits that are not the factory PIN, one repeated digit,
/// a repeated short block (1212..., 123123) or a run such as 123456 / 987654.
pub fn validate(pin: &str) -> Result<(), PinError> {
    let digits = pin.as_bytes();
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return Err(PinError::NotDigits);
    }
    if !(MIN_LEN..=MAX_LEN).contains(&digits.len()) {
        return Err(PinError::Length);
    }
    if pin == FACTORY_PIN || is_repeating(digits) || is_run(digits) {
        return Err(PinError::TooSimple);
    }
    Ok(())
}

fn is_repeating(digits: &[u8]) -> bool {
    (1..=digits.len() / 2)
        .filter(|len| digits.len().is_multiple_of(*len))
        .any(|len| digits.chunks(len).all(|chunk| chunk == &digits[..len]))
}

/// Every step is +1 or every step is -1, wrapping between 9 and 0.
fn is_run(digits: &[u8]) -> bool {
    let steps = |step: u8| {
        digits
            .windows(2)
            .all(|w| (w[0] - b'0' + step) % 10 == w[1] - b'0')
    };
    steps(1) || steps(9)
}

/// A credential that is safe to pass on as one line of input.
pub fn is_plausible_credential(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_ordinary_pins() {
        for pin in ["258369", "904817", "112358", "120394857610"] {
            assert_eq!(validate(pin), Ok(()), "{pin}");
        }
    }

    #[test]
    fn rejects_simple_pins() {
        for pin in [
            FACTORY_PIN,
            "000000",
            "121212",
            "123123",
            "123456",
            "654321",
            "1234567890",
            "9876543210",
            "890123",
            "210987",
        ] {
            assert_eq!(validate(pin), Err(PinError::TooSimple), "{pin}");
        }
    }

    #[test]
    fn rejects_wrong_shape() {
        assert_eq!(validate(""), Err(PinError::NotDigits));
        assert_eq!(validate("12a456"), Err(PinError::NotDigits));
        assert_eq!(validate("٢٥٨٣٦٩"), Err(PinError::NotDigits));
        assert_eq!(validate("25836"), Err(PinError::Length));
        assert_eq!(validate("2583691470258"), Err(PinError::Length));
    }

    #[test]
    fn credentials_must_fit_one_line() {
        assert!(is_plausible_credential("parola çok uzun değil"));
        assert!(!is_plausible_credential(""));
        assert!(!is_plausible_credential("a\nroot:x"));
        assert!(!is_plausible_credential("a\0b"));
        assert!(!is_plausible_credential(&"x".repeat(129)));
    }
}
