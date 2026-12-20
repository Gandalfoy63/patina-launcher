//! Release listings from GitHub and Forgejo, which share the fields Patina uses.

use serde::Deserialize;

use crate::Os;
use crate::registry::{EmulatorInfo, Package};

#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub prerelease: bool,
    pub assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub size: u64,
    pub browser_download_url: String,
    /// GitHub publishes `sha256:<hex>`; Forgejo publishes nothing.
    #[serde(default)]
    pub digest: Option<String>,
}

impl ReleaseAsset {
    /// The published SHA-256, lowercase hex, when the host provides one.
    pub fn sha256(&self) -> Option<String> {
        let digest = self.digest.as_deref()?.strip_prefix("sha256:")?;
        let is_hex = digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit());
        is_hex.then(|| digest.to_ascii_lowercase())
    }
}

impl Release {
    /// The version shown to the user: the tag without a leading `v`.
    pub fn version(&self) -> &str {
        self.tag_name.strip_prefix('v').unwrap_or(&self.tag_name)
    }
}

/// The file to download for this system, with the package rule it matched.
pub fn select_asset<'a>(
    emulator: &'static EmulatorInfo,
    release: &'a Release,
    os: Os,
    is_steam_deck: bool,
) -> Option<(&'static Package, &'a ReleaseAsset)> {
    let mut packages: Vec<&'static Package> = emulator.packages_for(os).collect();
    // On a Steam Deck the Deck build comes first; elsewhere it is never used.
    packages.retain(|package| is_steam_deck || !package.is_steam_deck_build);
    packages.sort_by_key(|package| !package.is_steam_deck_build);
    packages.into_iter().find_map(|package| {
        release
            .assets
            .iter()
            .find(|asset| matches(package, &asset.name))
            .map(|asset| (package, asset))
    })
}

fn matches(package: &Package, name: &str) -> bool {
    name.ends_with(package.name_ends_with)
        && package.name_contains.iter().all(|part| name.contains(part))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::find;

    fn release(names: &[&str]) -> Release {
        Release {
            tag_name: "v1.0.0".into(),
            prerelease: false,
            assets: names
                .iter()
                .map(|name| ReleaseAsset {
                    name: (*name).into(),
                    size: 1,
                    browser_download_url: format!("https://example.invalid/{name}"),
                    digest: None,
                })
                .collect(),
        }
    }

    // File names from the real releases checked on 2026-12-20.
    const EDEN: &[&str] = &[
        "Eden-Linux-amd64-gcc-standard.AppImage.zsync",
        "Eden-Linux-v0.2.1-aarch64-gcc-standard.AppImage",
        "Eden-Linux-v0.2.1-amd64-clang-pgo.AppImage",
        "Eden-Linux-v0.2.1-amd64-gcc-standard.AppImage",
        "Eden-Linux-v0.2.1-steamdeck-gcc-standard.AppImage",
        "Eden-Windows-v0.2.1-amd64-gcc-standard.zip",
        "Eden-Windows-v0.2.1-amd64-msvc-standard.zip",
        "Eden-Windows-v0.2.1-arm64-clang-pgo.zip",
    ];
    const RYUBING: &[&str] = &[
        "ryujinx-1.4.0-arm64.AppImage",
        "ryujinx-1.4.0-linux_x64.tar.gz",
        "ryujinx-1.4.0-win_arm64.zip",
        "ryujinx-1.4.0-win_x64.7z",
        "ryujinx-1.4.0-win_x64.zip",
        "ryujinx-1.4.0-x64.AppImage",
    ];
    const PCSX2: &[&str] = &[
        "pcsx2-v2.8.2-linux-appimage-x64-Qt.AppImage",
        "pcsx2-v2.8.2-linux-flatpak-x64-Qt.flatpak",
        "pcsx2-v2.8.2-windows-x64-installer.exe",
        "pcsx2-v2.8.2-windows-x64-Qt-symbols.7z",
        "pcsx2-v2.8.2-windows-x64-Qt.7z",
    ];

    fn pick(id: &str, names: &[&str], os: Os, is_steam_deck: bool) -> Option<String> {
        let release = release(names);
        select_asset(find(id).unwrap(), &release, os, is_steam_deck)
            .map(|(_, asset)| asset.name.clone())
    }

    #[test]
    fn picks_eden_builds() {
        assert_eq!(
            pick("eden", EDEN, Os::Linux, false).as_deref(),
            Some("Eden-Linux-v0.2.1-amd64-gcc-standard.AppImage")
        );
        assert_eq!(
            pick("eden", EDEN, Os::Linux, true).as_deref(),
            Some("Eden-Linux-v0.2.1-steamdeck-gcc-standard.AppImage")
        );
        assert_eq!(
            pick("eden", EDEN, Os::Windows, false).as_deref(),
            Some("Eden-Windows-v0.2.1-amd64-msvc-standard.zip")
        );
    }

    #[test]
    fn picks_ryubing_and_pcsx2_builds() {
        assert_eq!(
            pick("ryubing", RYUBING, Os::Linux, false).as_deref(),
            Some("ryujinx-1.4.0-x64.AppImage")
        );
        assert_eq!(
            pick("ryubing", RYUBING, Os::Linux, true).as_deref(),
            Some("ryujinx-1.4.0-x64.AppImage")
        );
        assert_eq!(
            pick("ryubing", RYUBING, Os::Windows, false).as_deref(),
            Some("ryujinx-1.4.0-win_x64.zip")
        );
        assert_eq!(
            pick("pcsx2", PCSX2, Os::Linux, false).as_deref(),
            Some("pcsx2-v2.8.2-linux-appimage-x64-Qt.AppImage")
        );
        assert_eq!(
            pick("pcsx2", PCSX2, Os::Windows, false).as_deref(),
            Some("pcsx2-v2.8.2-windows-x64-Qt.7z")
        );
    }

    #[test]
    fn finds_nothing_when_the_build_is_missing() {
        assert_eq!(
            pick("pcsx2", &["pcsx2-v2.8.2-macos-Qt.tar.xz"], Os::Linux, false),
            None
        );
    }

    #[test]
    fn parses_github_and_forgejo_listings() {
        let github = r#"{"tag_name":"v2.8.2","prerelease":false,"assets":[{"name":"a.7z","size":5,
            "browser_download_url":"https://x/a.7z","digest":"sha256:0C46BB6A88AA2782B10853A7B07CF3387BA99CBEF2B966372CD2315B8571ABEA"}]}"#;
        let release: Release = serde_json::from_str(github).unwrap();
        assert_eq!(release.version(), "2.8.2");
        assert_eq!(
            release.assets[0].sha256().as_deref(),
            Some("0c46bb6a88aa2782b10853a7b07cf3387ba99cbef2b966372cd2315b8571abea")
        );

        let forgejo = r#"{"tag_name":"1.4.0","assets":[{"name":"b.zip","size":7,"browser_download_url":"https://y/b.zip"}]}"#;
        let release: Release = serde_json::from_str(forgejo).unwrap();
        assert_eq!(release.version(), "1.4.0");
        assert_eq!(release.assets[0].sha256(), None);
    }

    #[test]
    fn ignores_malformed_digests() {
        let asset = ReleaseAsset {
            name: "a".into(),
            size: 1,
            browser_download_url: String::new(),
            digest: Some("sha256:nothex".into()),
        };
        assert_eq!(asset.sha256(), None);
    }
}
