//! Box art from the libretro-thumbnails project, by the verified No-Intro or
//! Redump name. No key. The images live in one GitHub repository per system:
//! `https://raw.githubusercontent.com/libretro-thumbnails/<System>/master/Named_Boxarts/<Name>.png`.
//! (thumbnails.libretro.com answered 404 when checked on 2026-12-20.)

use patina_core::platform::Platform;

const BASE: &str = "https://raw.githubusercontent.com/libretro-thumbnails";

/// libretro's system name.
pub fn system_name(platform: Platform) -> Option<&'static str> {
    Some(match platform {
        Platform::Nes => "Nintendo - Nintendo Entertainment System",
        Platform::Snes => "Nintendo - Super Nintendo Entertainment System",
        Platform::N64 => "Nintendo - Nintendo 64",
        Platform::Gb => "Nintendo - Game Boy",
        Platform::Gbc => "Nintendo - Game Boy Color",
        Platform::Gba => "Nintendo - Game Boy Advance",
        Platform::Nds => "Nintendo - Nintendo DS",
        Platform::N3ds => "Nintendo - Nintendo 3DS",
        Platform::GameCube => "Nintendo - GameCube",
        Platform::Wii => "Nintendo - Wii",
        Platform::Ps1 => "Sony - PlayStation",
        Platform::Ps2 => "Sony - PlayStation 2",
        Platform::Psp => "Sony - PlayStation Portable",
        Platform::Genesis => "Sega - Mega Drive - Genesis",
        Platform::Saturn => "Sega - Saturn",
        Platform::Dreamcast => "Sega - Dreamcast",
        _ => return None,
    })
}

/// libretro replaces `&*/:\`<>?\|` and `"` in file names with `_`.
pub fn thumbnail_name(game_name: &str) -> String {
    game_name
        .chars()
        .map(|c| if "&*/:`<>?\\|\"".contains(c) { '_' } else { c })
        .collect()
}

pub fn boxart_url(platform: Platform, game_name: &str) -> Option<String> {
    let repository = system_name(platform)?.replace(' ', "_");
    let file = patina_core::sources::encode_segment(&format!("{}.png", thumbnail_name(game_name)));
    Some(format!("{BASE}/{repository}/master/Named_Boxarts/{file}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_box_art_addresses() {
        assert_eq!(
            boxart_url(Platform::Ps2, "007 - Agent Under Fire (Korea)").as_deref(),
            Some(
                "https://raw.githubusercontent.com/libretro-thumbnails/Sony_-_PlayStation_2/master/Named_Boxarts/007%20-%20Agent%20Under%20Fire%20%28Korea%29.png"
            )
        );
        assert_eq!(thumbnail_name("Tom & Jerry: Fists"), "Tom _ Jerry_ Fists");
        assert_eq!(boxart_url(Platform::Switch, "x"), None);
    }
}
