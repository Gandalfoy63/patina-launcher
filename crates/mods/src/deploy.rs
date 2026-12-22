//! Placing mods into a folder Patina owns, such as an emulator's mod
//! folder for one game: every enabled mod's files are hard-linked there
//! (copied across drives) in load order, and a manifest lists what was
//! placed, so the next deployment removes exactly that. A file Patina did
//! not place is never replaced or removed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::{Result, io_error};

/// A staged mod: its folder and its files, relative with `/` separators.
pub struct Layer {
    pub folder: PathBuf,
    pub files: Vec<String>,
}

/// What a deployment did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Deployed {
    /// Relative to the target, as placed.
    pub placed: Vec<String>,
    /// Files left out because something Patina did not place is there.
    pub skipped: Vec<String>,
}

fn read_manifest(manifest: &Path) -> Result<Vec<String>> {
    match std::fs::read_to_string(manifest) {
        Ok(text) => Ok(serde_json::from_str(&text).unwrap_or_default()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(io_error(manifest)(error)),
    }
}

fn write_manifest(manifest: &Path, placed: &[String]) -> Result<()> {
    if let Some(parent) = manifest.parent() {
        std::fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    let partial = manifest.with_extension("partial");
    let text = serde_json::to_vec(placed).map_err(|error| io_error(manifest)(error.into()))?;
    std::fs::write(&partial, text).map_err(io_error(&partial))?;
    std::fs::rename(&partial, manifest).map_err(io_error(manifest))
}

/// A relative path that stays below the target.
fn is_contained(relative: &str) -> bool {
    !relative.is_empty()
        && !relative.starts_with('/')
        && relative.split('/').all(|part| {
            !part.is_empty() && part != "." && part != ".." && !part.contains(['\\', ':'])
        })
}

/// Removes empty folders from `folder` up to, not including, `stop`.
fn remove_empty_parents(mut folder: &Path, stop: &Path) {
    while folder != stop && folder.starts_with(stop) {
        if std::fs::remove_dir(folder).is_err() {
            break;
        }
        let Some(parent) = folder.parent() else {
            break;
        };
        folder = parent;
    }
}

/// Removes what the last deployment into `target` placed.
fn clear(target: &Path, manifest: &Path) -> Result<()> {
    for relative in read_manifest(manifest)? {
        if !is_contained(&relative) {
            continue;
        }
        let path = target.join(&relative);
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(io_error(&path)(error)),
        }
        if let Some(parent) = path.parent() {
            remove_empty_parents(parent, target);
        }
    }
    write_manifest(manifest, &[])
}

fn link_or_copy(source: &Path, destination: &Path) -> Result<()> {
    if std::fs::hard_link(source, destination).is_ok() {
        return Ok(());
    }
    std::fs::copy(source, destination)
        .map(|_| ())
        .map_err(io_error(destination))
}

/// Replaces the last deployment into `target` with `layers`, lowest
/// priority first. `map` gives each file's place below `target`, or `None`
/// to leave it out. Blocking.
pub fn deploy(
    target: &Path,
    manifest: &Path,
    layers: &[Layer],
    map: impl Fn(&str) -> Option<String>,
) -> Result<Deployed> {
    clear(target, manifest)?;
    // Later layers win; paths compare without case, as Windows games do.
    let mut chosen: BTreeMap<String, (PathBuf, String)> = BTreeMap::new();
    for layer in layers {
        for file in &layer.files {
            let Some(relative) = map(file) else {
                continue;
            };
            if !is_contained(&relative) || !is_contained(file) {
                continue;
            }
            chosen.insert(relative.to_lowercase(), (layer.folder.join(file), relative));
        }
    }
    let mut deployed = Deployed::default();
    for (source, relative) in chosen.into_values() {
        let destination = target.join(&relative);
        if destination.symlink_metadata().is_ok() {
            deployed.skipped.push(relative);
            continue;
        }
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent).map_err(io_error(parent))?;
        }
        link_or_copy(&source, &destination)?;
        deployed.placed.push(relative);
        // Written as it goes, so a failure part way still lets the next
        // deployment remove what was placed.
        write_manifest(manifest, &deployed.placed)?;
    }
    Ok(deployed)
}

/// Removes everything the last deployment into `target` placed. Blocking.
pub fn undeploy(target: &Path, manifest: &Path) -> Result<()> {
    clear(target, manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(root: &Path, name: &str, files: &[(&str, &str)]) -> Layer {
        let folder = root.join(name);
        for (file, content) in files {
            let path = folder.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        Layer {
            folder,
            files: files.iter().map(|(file, _)| (*file).to_owned()).collect(),
        }
    }

    #[test]
    fn later_mods_win_and_other_files_stay() {
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("load/0100ABCD00000000/Patina");
        let manifest = temp.path().join("deployed.json");
        std::fs::create_dir_all(target.join("romfs")).unwrap();
        std::fs::write(target.join("romfs/mine.bin"), "own").unwrap();
        let layers = [
            layer(
                temp.path(),
                "1",
                &[("romfs/a.bin", "first"), ("romfs/mine.bin", "mod")],
            ),
            layer(
                temp.path(),
                "2",
                &[("romfs/A.bin", "second"), ("cheats/0123.txt", "[x]")],
            ),
        ];

        let deployed = deploy(&target, &manifest, &layers, |file| {
            (!file.starts_with("cheats/")).then(|| file.to_owned())
        })
        .unwrap();
        assert_eq!(deployed.placed, ["romfs/A.bin"]);
        assert_eq!(deployed.skipped, ["romfs/mine.bin"]);
        assert_eq!(
            std::fs::read_to_string(target.join("romfs/A.bin")).unwrap(),
            "second"
        );
        assert_eq!(
            std::fs::read_to_string(target.join("romfs/mine.bin")).unwrap(),
            "own"
        );
        assert!(!target.join("cheats").exists());

        deploy(&target, &manifest, &layers[..1], |file| {
            Some(file.to_owned())
        })
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(target.join("romfs/a.bin")).unwrap(),
            "first"
        );

        undeploy(&target, &manifest).unwrap();
        assert!(!target.join("romfs/a.bin").exists());
        assert_eq!(
            std::fs::read_to_string(target.join("romfs/mine.bin")).unwrap(),
            "own"
        );
    }

    #[test]
    fn files_outside_the_target_are_never_placed() {
        assert!(!is_contained("../x"));
        assert!(!is_contained("a/../../x"));
        assert!(!is_contained("/etc/x"));
        assert!(!is_contained("C:/x"));
        assert!(is_contained("romfs/a.bin"));
    }
}
