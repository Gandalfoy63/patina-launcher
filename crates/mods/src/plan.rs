//! The overlay that shows a game its enabled mods: written by the launcher
//! whenever a game's mods change, read when the game starts.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{ModError, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    /// The game folder the overlay covers.
    pub target: PathBuf,
    /// The folder holding every staged mod of the game.
    pub layers_root: PathBuf,
    /// Staged mod folder names under `layers_root`, top first: the last mod
    /// in the load order comes first and wins.
    pub layers: Vec<String>,
    /// Where the game's own writes go, kept per mod profile.
    pub upper: PathBuf,
    /// Scratch space the overlay needs, on the same drive as `upper`.
    pub work: PathBuf,
}

impl Plan {
    /// `load_order` lowest priority first, as the person sorts it.
    pub fn new(
        target: PathBuf,
        layers_root: PathBuf,
        load_order: &[String],
        upper: PathBuf,
        work: PathBuf,
    ) -> Self {
        Self {
            target,
            layers_root,
            layers: load_order.iter().rev().cloned().collect(),
            upper,
            work,
        }
    }

    pub fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).map_err(crate::io_error(path))?;
        serde_json::from_str(&text).map_err(|error| ModError::InvalidPlan(error.to_string()))
    }

    /// Checks every folder before anything is mounted.
    pub fn check(&self) -> Result<()> {
        let is_absolute = [&self.target, &self.layers_root, &self.upper, &self.work]
            .iter()
            .all(|path| path.is_absolute());
        if !is_absolute {
            return Err(ModError::InvalidPlan(
                "every folder must be absolute".to_owned(),
            ));
        }
        if !self.target.is_dir() {
            return Err(ModError::InvalidPlan(
                "the game folder is missing".to_owned(),
            ));
        }
        if self.layers.is_empty() {
            return Err(ModError::InvalidPlan("no mod is enabled".to_owned()));
        }
        for layer in &self.layers {
            let is_plain_name = !layer.is_empty()
                && !layer.starts_with('.')
                && !layer.contains(['/', '\\', ':', ',']);
            if !is_plain_name || !self.layers_root.join(layer).is_dir() {
                return Err(ModError::InvalidPlan(format!(
                    "mod folder {layer} is missing"
                )));
            }
        }
        Ok(())
    }

    /// Overlay mount options. Layers are named relative to `layers_root`,
    /// the working folder while mounting, which keeps the options under the
    /// kernel's one page limit with many mods.
    pub fn mount_options(&self) -> String {
        let mut lower: Vec<String> = self.layers.clone();
        lower.push(escape(&self.target));
        format!(
            "lowerdir={},upperdir={},workdir={}",
            lower.join(":"),
            escape(&self.upper),
            escape(&self.work)
        )
    }
}

/// Overlay options separate with `,` and `:`; a backslash escapes them.
fn escape(path: &Path) -> String {
    let mut escaped = String::new();
    for character in path.to_string_lossy().chars() {
        if matches!(character, '\\' | ',' | ':') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_mod_in_the_load_order_is_on_top() {
        let plan = Plan::new(
            PathBuf::from("/games/Skyrim, Special"),
            PathBuf::from("/mods"),
            &["3".to_owned(), "9".to_owned()],
            PathBuf::from("/writes/1"),
            PathBuf::from("/work/1"),
        );
        assert_eq!(plan.layers, ["9", "3"]);
        assert_eq!(
            plan.mount_options(),
            r"lowerdir=9:3:/games/Skyrim\, Special,upperdir=/writes/1,workdir=/work/1"
        );
    }

    #[test]
    fn plans_with_missing_or_odd_folders_are_refused() {
        let temp = tempfile::tempdir().unwrap();
        let game = temp.path().join("game");
        let mods = temp.path().join("mods");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::create_dir_all(mods.join("1")).unwrap();
        let plan = |layers: &[&str]| {
            Plan::new(
                game.clone(),
                mods.clone(),
                &layers
                    .iter()
                    .map(|layer| (*layer).to_owned())
                    .collect::<Vec<_>>(),
                temp.path().join("upper"),
                temp.path().join("work"),
            )
        };
        assert!(plan(&["1"]).check().is_ok());
        assert!(plan(&["2"]).check().is_err());
        assert!(plan(&["../1"]).check().is_err());
        assert!(plan(&[]).check().is_err());
    }
}
