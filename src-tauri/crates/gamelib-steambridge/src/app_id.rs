//! The one rule for a Steam app id in this crate (97 IN-02).

/// The most digits of a Steam app id.
const APP_ID_DIGITS_MAX: usize = 10;

/// `true` for one to ten ASCII digits (`/^[0-9]{1,10}$/`).
pub(crate) fn is_steam_app_id(app_id: &str) -> bool {
    (1..=APP_ID_DIGITS_MAX).contains(&app_id.len()) && app_id.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::is_steam_app_id;

    #[test]
    fn a_steam_app_id_is_one_to_ten_ascii_digits() {
        for id in ["1", "206060", "1234567890"] {
            assert!(is_steam_app_id(id), "{id}");
        }
        for id in ["", "12345678901", "20a", " 1", "-1", "\u{0661}"] {
            assert!(!is_steam_app_id(id), "{id:?}");
        }
    }
}
