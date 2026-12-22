//! Switch cheat files in the Atmosphere format: `cheats/<build id>.txt`,
//! with `[Cheat name]` sections. A cheat applies only to the game build
//! whose id starts with the file name.

/// Atmosphere names a game build by the first 8 bytes of its build id.
const BUILD_ID_LENGTH: usize = 16;

/// The build id a cheat file is for, from `cheats/<build id>.txt`.
pub fn build_id(relative: &str) -> Option<String> {
    let name = relative.strip_prefix("cheats/")?.strip_suffix(".txt")?;
    let is_build_id = name.len() == BUILD_ID_LENGTH
        && name.chars().all(|character| character.is_ascii_hexdigit());
    is_build_id.then(|| name.to_ascii_uppercase())
}

/// Whether a staged mod path is a cheat.
pub fn is_cheat(relative: &str) -> bool {
    relative.to_ascii_lowercase().starts_with("cheats/")
}

/// The names of the cheats in a cheat file, in order. Ryubing skips a
/// file with a malformed section, so this returns nothing for one.
pub fn names(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut current: Option<String> = None;
    let mut has_instructions = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            if !line.ends_with(']') || line.len() < 3 {
                return Vec::new();
            }
            if let Some(name) = current.take().filter(|_| has_instructions) {
                names.push(name);
            }
            current = Some(line[1..line.len() - 1].to_owned());
            has_instructions = false;
        } else if !line.is_empty() {
            has_instructions = true;
            current.get_or_insert_with(|| "<default>".to_owned());
        }
    }
    if let Some(name) = current.filter(|_| has_instructions) {
        names.push(name);
    }
    names
}

/// A line of Ryubing's `cheats/enabled.txt` that turns a cheat on.
pub fn ryubing_enabled_line(build_id: &str, name: &str) -> String {
    format!("{build_id}-<{name} Cheat>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_cheat_names_like_ryubing() {
        let text = "[Infinite health]\n04000000 0123 00000063\n\n[Empty]\n[Max money]\n04000000 0456 0000270F\n";
        assert_eq!(names(text), ["Infinite health", "Max money"]);
        assert!(names("[Broken\n04000000 0 0\n").is_empty());
        assert_eq!(names("04000000 0 0\n"), ["<default>"]);
    }

    #[test]
    fn cheat_files_are_named_by_build_id() {
        assert_eq!(
            build_id("cheats/0123456789abcdef.txt").as_deref(),
            Some("0123456789ABCDEF")
        );
        assert_eq!(build_id("cheats/readme.txt"), None);
        assert_eq!(build_id("romfs/0123456789abcdef.txt"), None);
        assert_eq!(
            ryubing_enabled_line("0123456789ABCDEF", "Max money"),
            "0123456789ABCDEF-<Max money Cheat>"
        );
    }
}
