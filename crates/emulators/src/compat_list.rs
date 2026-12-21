//! Public emulator compatibility lists. PCSX2's game database rates each
//! PlayStation 2 disc by serial, from 1 (nothing boots) to 6 (perfect).

use std::collections::HashMap;

/// The database at the PCSX2 project, text only, read without running anything.
pub const PCSX2_GAME_INDEX_URL: &str =
    "https://raw.githubusercontent.com/PCSX2/pcsx2/master/bin/resources/GameIndex.yaml";
pub const MAX_GAME_INDEX_BYTES: u64 = 16 * 1024 * 1024;
const MAX_PCSX2_COMPAT: u8 = 6;

/// Serial to PCSX2 rating. Reads only top-level `SERIAL:` keys and their
/// `compat:` lines, so the rest of the YAML never matters.
pub fn parse_pcsx2_game_index(text: &str) -> HashMap<String, u8> {
    let mut ratings = HashMap::new();
    let mut serial: Option<&str> = None;
    for line in text.lines() {
        if let Some(key) = line.strip_suffix(':')
            && !line.starts_with([' ', '#'])
        {
            serial = is_serial(key).then_some(key);
            continue;
        }
        let Some(current) = serial else {
            continue;
        };
        if let Some(value) = line.strip_prefix("  compat:")
            && let Ok(rating) = value.trim().parse::<u8>()
            && (1..=MAX_PCSX2_COMPAT).contains(&rating)
        {
            ratings.insert(current.to_owned(), rating);
        }
    }
    ratings
}

/// `SLUS-20312`: four capitals, a dash, five digits.
fn is_serial(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes[..4].iter().all(u8::is_ascii_uppercase)
        && bytes[4] == b'-'
        && bytes[5..].iter().all(u8::is_ascii_digit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ratings_by_serial() {
        let text = "# PCSX2 Game Database!\nALCH-00001:\n  name: \"Katakamuna\"\n  region: \"NTSC-J\"\nSLUS-20062:\n  name: \"Grand Theft Auto III\"\n  region: \"NTSC-U\"\n  compat: 5\nSLES-50330:\n  name: \"Some game\"\n  compat: 2\n  gameFixes:\n    - EETimingHack\n  speedHacks:\n    compat: 9\nbad-key:\n  compat: 4\n";
        let ratings = parse_pcsx2_game_index(text);
        assert_eq!(ratings.len(), 2);
        assert_eq!(ratings["SLUS-20062"], 5);
        assert_eq!(
            ratings["SLES-50330"], 2,
            "an indented compat key further down is not the rating"
        );
        assert!(!ratings.contains_key("ALCH-00001"));
    }
}
