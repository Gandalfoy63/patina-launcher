//! A Switch game's updates and DLC, handed to the emulator from the game's
//! own folder: nothing is installed into the emulator's storage.
//!
//! Eden reads folders of packages listed in its settings, which Patina adds
//! for the length of a game. Ryubing keeps a list per game, in `updates.json`
//! and `dlc.json`; what the player chose there is kept.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use patina_core::emulator_data::{ConfigSetting, is_valid_setting};
use patina_importers::console_title::{TitlePart, switch_file, switch_package_files, switch_title};
use patina_importers::rom_folder::switch_title_id;
use serde::{Deserialize, Serialize};

use crate::game_settings::{self, SettingsFile};
use crate::ini::Ini;
use crate::{EmulatorError, Result, io_error};

const PACKAGES: &[&str] = &["nsp", "nsz", "xci", "xcz"];
/// The game's folder and those right inside it.
const MAX_DEPTH: usize = 2;
const MAX_FILES: usize = 4096;
const EDEN_SECTION: &str = "UI";
const EDEN_FOLDERS: &str = "Paths\\external_content_dirs";

/// What lies beside a game's file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchContent {
    base_id: String,
    folder: PathBuf,
    /// The newest of each: title id, version and file.
    updates: Vec<Package>,
    dlc: Vec<Package>,
    /// Another game's packages are in the folder too.
    is_shared_folder: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Package {
    title_id: String,
    version: u32,
    path: PathBuf,
}

impl SwitchContent {
    pub fn is_empty(&self) -> bool {
        self.updates.is_empty() && self.dlc.is_empty()
    }
}

/// `Game [0100...800][v65536].nsp` is version 65536.
fn version_of(path: &Path) -> u32 {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.split(['[', ']'])
        .find_map(|part| part.strip_prefix(['v', 'V'])?.parse().ok())
        .unwrap_or(0)
}

fn title_id_of(path: &Path) -> Option<String> {
    switch_title_id(path).or_else(|| switch_file(path)?.title_id)
}

fn is_package(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        let extension = extension.to_string_lossy().to_ascii_lowercase();
        PACKAGES.contains(&extension.as_str())
    })
}

/// The updates and DLC of the game in `rom`. `None` when the file does not
/// say which game it is. Blocking.
pub fn find(rom: &Path) -> Option<SwitchContent> {
    let (_, base_id) = switch_title(&title_id_of(rom)?)?;
    let folder = rom.parent()?.to_owned();
    let mut newest: BTreeMap<String, (TitlePart, Package)> = BTreeMap::new();
    let mut is_shared_folder = false;
    let packages = walkdir::WalkDir::new(&folder)
        .max_depth(MAX_DEPTH)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_file() && is_package(entry.path()))
        .take(MAX_FILES);
    for entry in packages {
        let path = entry.into_path();
        let Some(title_id) = title_id_of(&path) else {
            continue;
        };
        let Some((part, base)) = switch_title(&title_id) else {
            continue;
        };
        if !base.eq_ignore_ascii_case(&base_id) {
            is_shared_folder = true;
            continue;
        }
        let version = version_of(&path);
        let is_newer = newest
            .get(&title_id)
            .is_none_or(|(_, known)| version > known.version);
        if is_newer {
            let package = Package {
                title_id: title_id.clone(),
                version,
                path,
            };
            newest.insert(title_id, (part, package));
        }
    }
    let of = |wanted: TitlePart| {
        newest
            .values()
            .filter(|(part, _)| *part == wanted)
            .map(|(_, package)| package.clone())
            .collect()
    };
    Some(SwitchContent {
        updates: of(TitlePart::Update),
        dlc: of(TitlePart::Dlc),
        base_id,
        folder,
        is_shared_folder,
    })
}

/// The settings that make Eden read the game's folder, after those it has.
/// Empty when there is nothing to add. A folder with other games is left
/// out: Eden would read every one of them at each start.
pub fn eden_settings(file: &SettingsFile, content: &SwitchContent) -> Result<Vec<ConfigSetting>> {
    let SettingsFile::Ini(path) = file else {
        return Ok(Vec::new());
    };
    if content.is_empty() || content.is_shared_folder {
        return Ok(Vec::new());
    }
    // What an earlier game left must not count as the player's own.
    game_settings::restore(file)?;
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(io_error(path)(error)),
    };
    let ini = Ini::parse(&text);
    let folder = content.folder.to_string_lossy().replace('\\', "/");
    let count: u32 = ini
        .get(EDEN_SECTION, &format!("{EDEN_FOLDERS}\\size"))
        .and_then(|size| size.parse().ok())
        .unwrap_or(0);
    let is_listed = (1..=count).any(|index| {
        ini.get(EDEN_SECTION, &format!("{EDEN_FOLDERS}\\{index}\\path"))
            .is_some_and(|known| known.trim_matches('"') == folder)
    });
    if is_listed {
        return Ok(Vec::new());
    }
    let next = count + 1;
    let setting = |key: String, value: String| ConfigSetting {
        section: EDEN_SECTION.to_owned(),
        key,
        value,
    };
    let settings = vec![
        setting(format!("{EDEN_FOLDERS}\\size"), next.to_string()),
        setting(format!("{EDEN_FOLDERS}\\{next}\\path"), folder),
    ];
    if settings.iter().all(is_valid_setting) {
        Ok(settings)
    } else {
        Err(EmulatorError::WrongFile("folder Eden can read"))
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Updates {
    #[serde(default)]
    selected: String,
    #[serde(default)]
    paths: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct DlcPackage {
    path: String,
    dlc_nca_list: Vec<DlcFile>,
}

#[derive(Debug, Serialize, Deserialize)]
struct DlcFile {
    path: String,
    title_id: u64,
    is_enabled: bool,
}

/// `None` when there is no such list. One Patina cannot read is an error, and
/// stays as it is.
fn read_list<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map(Some)
            .map_err(|_| EmulatorError::WrongFile("list of updates or DLC")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error(path)(error)),
    }
}

fn write_list<T: Serialize>(path: &Path, list: &T) -> Result<()> {
    let text = serde_json::to_string_pretty(list)
        .map_err(|_| EmulatorError::WrongFile("list of updates or DLC"))?;
    game_settings::write_atomically(path, &text)
}

fn is_nsp(package: &Package) -> bool {
    package
        .path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("nsp"))
}

/// Adds the updates and DLC to Ryubing's lists for this game. It reads `nsp`
/// packages only. A new update is selected; afterwards the choice is the
/// player's. Blocking.
pub fn register_with_ryubing(data_dir: &Path, content: &SwitchContent) -> Result<()> {
    let folder = data_dir
        .join("games")
        .join(content.base_id.to_ascii_lowercase());
    register_updates(&folder.join("updates.json"), content)?;
    register_dlc(&folder.join("dlc.json"), content)
}

/// Whether Patina listed a file that has gone since.
fn has_gone(path: &str, content: &SwitchContent) -> bool {
    let path = Path::new(path);
    path.starts_with(&content.folder) && !path.exists()
}

fn register_updates(path: &Path, content: &SwitchContent) -> Result<()> {
    let known: Option<Updates> = read_list(path)?;
    let newest = content
        .updates
        .iter()
        .find(|package| is_nsp(package))
        .map(|package| package.path.to_string_lossy().into_owned());
    if known.is_none() && newest.is_none() {
        return Ok(());
    }
    let mut list = known.unwrap_or_default();
    let before = (list.selected.clone(), list.paths.len());
    list.paths.retain(|known| !has_gone(known, content));
    if !list.selected.is_empty() && !list.paths.contains(&list.selected) {
        list.selected = newest.clone().unwrap_or_default();
    }
    if let Some(newest) = newest
        && !list.paths.contains(&newest)
    {
        list.paths.push(newest.clone());
        list.selected = newest;
    }
    if before == (list.selected.clone(), list.paths.len()) {
        return Ok(());
    }
    write_list(path, &list)
}

fn register_dlc(path: &Path, content: &SwitchContent) -> Result<()> {
    let known: Option<Vec<DlcPackage>> = read_list(path)?;
    let mut list = known.unwrap_or_default();
    let count = list.len();
    list.retain(|package| !has_gone(&package.path, content));
    let mut is_changed = list.len() != count;
    for package in content.dlc.iter().filter(|package| is_nsp(package)) {
        let file = package.path.to_string_lossy().into_owned();
        if list.iter().any(|known| known.path == file) {
            continue;
        }
        let title_id = u64::from_str_radix(&package.title_id, 16)
            .map_err(|_| EmulatorError::WrongFile("DLC"))?;
        let files: Vec<DlcFile> = switch_package_files(&package.path)
            .ok_or(EmulatorError::WrongFile("DLC package"))?
            .into_iter()
            .filter(|name| name.ends_with(".nca") && !name.ends_with(".cnmt.nca"))
            .map(|name| DlcFile {
                path: format!("/{name}"),
                title_id,
                is_enabled: true,
            })
            .collect();
        // An older version of the same DLC would be loaded instead.
        list.retain(|known| {
            !(Path::new(&known.path).starts_with(&content.folder)
                && known
                    .dlc_nca_list
                    .iter()
                    .any(|nca| nca.title_id == title_id))
        });
        list.push(DlcPackage {
            path: file,
            dlc_nca_list: files,
        });
        is_changed = true;
    }
    if is_changed {
        write_list(path, &list)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A package whose table lists `names`, without content.
    fn package(path: &Path, names: &[&str]) {
        let mut table = Vec::new();
        let mut texts = Vec::new();
        for name in names {
            table.extend([0; 16]);
            table.extend(u32::try_from(texts.len()).unwrap().to_le_bytes());
            table.extend([0; 4]);
            texts.extend(name.as_bytes());
            texts.push(0);
        }
        let mut bytes = b"PFS0".to_vec();
        bytes.extend(u32::try_from(names.len()).unwrap().to_le_bytes());
        bytes.extend(u32::try_from(texts.len()).unwrap().to_le_bytes());
        bytes.extend([0; 4]);
        bytes.extend(table);
        bytes.extend(texts);
        std::fs::write(path, bytes).unwrap();
    }

    fn game(folder: &Path) -> PathBuf {
        std::fs::create_dir_all(folder).unwrap();
        let rom = folder.join("Builders [010042000A986000][v0].nsp");
        for name in [
            "Builders [010042000A986000][v0].nsp",
            "Builders [010042000A986800][v262144].nsp",
            "Builders [010042000A986800][v327680].nsp",
        ] {
            package(&folder.join(name), &["a.nca"]);
        }
        package(
            &folder.join("Pack [010042000A987001][v0].nsp"),
            &["0a.nca", "0b.cnmt.nca", "0c.tik"],
        );
        rom
    }

    #[test]
    fn finds_the_newest_update_and_the_dlc() {
        let dir = tempfile::tempdir().unwrap();
        let rom = game(&dir.path().join("Builders"));
        let content = find(&rom).unwrap();
        assert_eq!(content.updates.len(), 1);
        assert_eq!(content.updates[0].version, 327_680);
        assert_eq!(content.dlc.len(), 1);
        assert!(!content.is_shared_folder);
        std::fs::write(rom.with_file_name("Other [0100000000010000][v0].xci"), "").unwrap();
        assert!(find(&rom).unwrap().is_shared_folder);
        assert_eq!(find(&dir.path().join("Unnamed.nsp")), None);
    }

    #[test]
    fn eden_reads_the_folder_for_one_game_and_forgets_it() {
        let dir = tempfile::tempdir().unwrap();
        let content = find(&game(&dir.path().join("Builders"))).unwrap();
        let ini = dir.path().join("qt-config.ini");
        let own = "[UI]\nPaths\\external_content_dirs\\1\\path = /own\nPaths\\external_content_dirs\\size = 1\n\n";
        std::fs::write(&ini, own).unwrap();
        let file = SettingsFile::Ini(ini.clone());
        let settings = eden_settings(&file, &content).unwrap();
        game_settings::apply(&file, &settings).unwrap();
        let text = std::fs::read_to_string(&ini).unwrap();
        assert!(text.contains("Paths\\external_content_dirs\\size = 2"));
        assert!(text.contains("Paths\\external_content_dirs\\1\\path = /own"));
        let folder = content.folder.to_string_lossy();
        assert!(text.contains(&format!("Paths\\external_content_dirs\\2\\path = {folder}")));
        // A second start after a crash adds it once.
        assert_eq!(eden_settings(&file, &content).unwrap(), settings);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), own);
    }

    #[test]
    fn ryubing_gets_the_newest_and_keeps_the_players_choice() {
        let dir = tempfile::tempdir().unwrap();
        let rom = game(&dir.path().join("Builders"));
        let data = dir.path().join("data");
        let list = data.join("games/010042000a986000");
        std::fs::create_dir_all(&list).unwrap();
        std::fs::write(
            list.join("updates.json"),
            r#"{"selected":"/own/a.nsp","paths":["/own/a.nsp"]}"#,
        )
        .unwrap();
        let read = |name: &str| -> serde_json::Value {
            serde_json::from_str(&std::fs::read_to_string(list.join(name)).unwrap()).unwrap()
        };
        register_with_ryubing(&data, &find(&rom).unwrap()).unwrap();
        let updates = read("updates.json");
        assert_eq!(updates["paths"].as_array().unwrap().len(), 2);
        assert!(updates["selected"].as_str().unwrap().contains("v327680"));
        let dlc = read("dlc.json");
        let files = dlc[0]["dlc_nca_list"].as_array().unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0]["path"], "/0a.nca");
        assert_eq!(files[0]["title_id"], 0x0100_4200_0A98_7001_u64);

        // The player turns the update off: it stays off.
        let own = updates.to_string().replace(
            &format!("\"selected\":{}", updates["selected"]),
            "\"selected\":\"\"",
        );
        std::fs::write(list.join("updates.json"), &own).unwrap();
        register_with_ryubing(&data, &find(&rom).unwrap()).unwrap();
        assert_eq!(read("updates.json")["selected"], "");

        // A newer one replaces the file: it is listed and selected.
        std::fs::remove_file(rom.with_file_name("Builders [010042000A986800][v327680].nsp"))
            .unwrap();
        package(
            &rom.with_file_name("Builders [010042000A986800][v393216].nsp"),
            &["a.nca"],
        );
        register_with_ryubing(&data, &find(&rom).unwrap()).unwrap();
        let updates = read("updates.json");
        assert_eq!(updates["paths"].as_array().unwrap().len(), 2);
        assert!(updates["selected"].as_str().unwrap().contains("v393216"));

        // A list Patina cannot read is not overwritten.
        std::fs::write(list.join("dlc.json"), "not json").unwrap();
        assert!(register_with_ryubing(&data, &find(&rom).unwrap()).is_err());
        assert_eq!(
            std::fs::read_to_string(list.join("dlc.json")).unwrap(),
            "not json"
        );
    }
}
