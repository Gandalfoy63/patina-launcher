//! "Can I run it?" on the game page (section 8.14). PC games are compared
//! with their Steam page's requirements, emulated games with what their
//! emulator's project publishes. Only memory, CPU threads and instruction
//! sets are checked: model names of processors and graphics cards are shown
//! next to this computer's, since comparing them would be a guess.

use patina_emulators::requirements::{self, InstructionSet, Tier};
use patina_metadata::steam_store::{self, RequirementLine, StoreRequirements};
use serde::Serialize;
use ts_rs::TS;

use crate::error::{CommandError, CommandResult};
use crate::hardware::HardwareInfo;
use crate::state::AppState;

const GIB: f64 = (1u64 << 30) as f64;
/// The memory the system reports is a little under what is installed.
const MEMORY_SLACK: f64 = 0.9;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CheckStatus {
    Below,
    Minimum,
    Recommended,
    /// Shown, not checked.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CheckKind {
    Os,
    Processor,
    Memory,
    Graphics,
    Storage,
    Threads,
    InstructionSet,
    /// Any other line of a store page, named by `label`.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct CheckItem {
    pub kind: CheckKind,
    /// The store page's own label, in English.
    pub label: String,
    pub minimum: Option<String>,
    pub recommended: Option<String>,
    pub mine: Option<String>,
    pub status: CheckStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case", tag = "kind")]
#[ts(export)]
pub enum CheckSource {
    Steam,
    Emulator {
        emulator_id: String,
        emulator_name: String,
        url: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct RunCheck {
    /// `None` when nothing is published for this game.
    pub source: Option<CheckSource>,
    pub items: Vec<CheckItem>,
    /// The lowest status of the checked items, `unknown` with none.
    pub verdict: CheckStatus,
}

fn memory_of(hardware: &HardwareInfo) -> String {
    format!("{} GB", (hardware.ram_bytes as f64 / GIB).round())
}

/// Compares this computer's memory with the required sizes, in bytes.
fn memory_status(ram_bytes: u64, minimum: Option<u64>, recommended: Option<u64>) -> CheckStatus {
    let meets = |required: u64| ram_bytes as f64 >= required as f64 * MEMORY_SLACK;
    match (minimum, recommended) {
        (_, Some(recommended)) if meets(recommended) => CheckStatus::Recommended,
        (Some(minimum), _) if meets(minimum) => CheckStatus::Minimum,
        (None, None) => CheckStatus::Unknown,
        (None, Some(_)) => CheckStatus::Minimum,
        (Some(_), _) => CheckStatus::Below,
    }
}

fn kind_of(label: &str) -> CheckKind {
    let label = label.to_ascii_lowercase();
    if label.starts_with("os") {
        CheckKind::Os
    } else if label.starts_with("processor") || label == "cpu" {
        CheckKind::Processor
    } else if label.starts_with("memory") || label == "ram" {
        CheckKind::Memory
    } else if label.starts_with("graphics") || label.starts_with("video") {
        CheckKind::Graphics
    } else if label.starts_with("storage") || label.starts_with("hard") {
        CheckKind::Storage
    } else {
        CheckKind::Other
    }
}

fn steam_items(requirements: &StoreRequirements, hardware: &HardwareInfo) -> Vec<CheckItem> {
    let mut items: Vec<CheckItem> = Vec::new();
    let mut add = |line: &RequirementLine, is_recommended: bool| {
        let kind = kind_of(&line.label);
        let index = items.iter().position(|item| {
            item.kind == kind && (kind != CheckKind::Other || item.label == line.label)
        });
        let item = match index {
            Some(index) => &mut items[index],
            None => {
                items.push(CheckItem {
                    kind,
                    label: line.label.clone(),
                    minimum: None,
                    recommended: None,
                    mine: None,
                    status: CheckStatus::Unknown,
                });
                items.last_mut().expect("an item was just added")
            }
        };
        if is_recommended {
            item.recommended = Some(line.value.clone());
        } else {
            item.minimum = Some(line.value.clone());
        }
    };
    for line in &requirements.minimum {
        add(line, false);
    }
    for line in &requirements.recommended {
        add(line, true);
    }
    for item in &mut items {
        match item.kind {
            CheckKind::Memory => {
                let minimum = item
                    .minimum
                    .as_deref()
                    .and_then(steam_store::parse_size_bytes);
                let recommended = item
                    .recommended
                    .as_deref()
                    .and_then(steam_store::parse_size_bytes);
                item.status = memory_status(hardware.ram_bytes, minimum, recommended);
                item.mine = Some(memory_of(hardware));
            }
            CheckKind::Processor => {
                item.mine = (!hardware.cpu.is_empty()).then(|| hardware.cpu.clone());
            }
            CheckKind::Graphics => {
                item.mine = hardware
                    .gpu_name
                    .clone()
                    .or_else(|| hardware.gpu.as_ref().map(|gpu| gpu.driver.clone()));
            }
            _ => {}
        }
    }
    items
}

fn instruction_set_status(
    minimum: Option<InstructionSet>,
    recommended: Option<InstructionSet>,
) -> CheckStatus {
    match (minimum, recommended) {
        (_, Some(set)) if set.is_supported() => CheckStatus::Recommended,
        (Some(set), _) if set.is_supported() => CheckStatus::Minimum,
        (None, None) => CheckStatus::Unknown,
        _ => CheckStatus::Below,
    }
}

fn threads_status(threads: u32, minimum: Option<u32>, recommended: Option<u32>) -> CheckStatus {
    if threads == 0 {
        return CheckStatus::Unknown;
    }
    match (minimum, recommended) {
        (_, Some(recommended)) if threads >= recommended => CheckStatus::Recommended,
        (Some(minimum), _) if threads >= minimum => CheckStatus::Minimum,
        (None, None) => CheckStatus::Unknown,
        (None, Some(_)) => CheckStatus::Minimum,
        (Some(_), _) => CheckStatus::Below,
    }
}

fn emulator_items(minimum: &Tier, recommended: &Tier, hardware: &HardwareInfo) -> Vec<CheckItem> {
    let gb = |value: Option<u32>| value.map(|value| format!("{value} GB"));
    let mut items = Vec::new();
    if minimum.ram_gb.is_some() || recommended.ram_gb.is_some() {
        let bytes = |value: Option<u32>| value.map(|value| u64::from(value) << 30);
        items.push(CheckItem {
            kind: CheckKind::Memory,
            label: "Memory".to_owned(),
            minimum: gb(minimum.ram_gb),
            recommended: gb(recommended.ram_gb),
            mine: Some(memory_of(hardware)),
            status: memory_status(
                hardware.ram_bytes,
                bytes(minimum.ram_gb),
                bytes(recommended.ram_gb),
            ),
        });
    }
    if minimum.cpu_threads.is_some() || recommended.cpu_threads.is_some() {
        items.push(CheckItem {
            kind: CheckKind::Threads,
            label: "Threads".to_owned(),
            minimum: minimum.cpu_threads.map(|threads| threads.to_string()),
            recommended: recommended.cpu_threads.map(|threads| threads.to_string()),
            mine: (hardware.cpu_threads > 0).then(|| hardware.cpu_threads.to_string()),
            status: threads_status(
                hardware.cpu_threads,
                minimum.cpu_threads,
                recommended.cpu_threads,
            ),
        });
    }
    if minimum.instruction_set.is_some() || recommended.instruction_set.is_some() {
        let strongest = [InstructionSet::Avx2, InstructionSet::Sse41]
            .into_iter()
            .find(|set| set.is_supported());
        items.push(CheckItem {
            kind: CheckKind::InstructionSet,
            label: "Instruction set".to_owned(),
            minimum: minimum.instruction_set.map(|set| set.name().to_owned()),
            recommended: recommended.instruction_set.map(|set| set.name().to_owned()),
            mine: strongest.map(|set| set.name().to_owned()),
            status: instruction_set_status(minimum.instruction_set, recommended.instruction_set),
        });
    }
    items
}

fn verdict(items: &[CheckItem]) -> CheckStatus {
    items
        .iter()
        .map(|item| item.status)
        .filter(|status| *status != CheckStatus::Unknown)
        .min()
        .unwrap_or(CheckStatus::Unknown)
}

async fn steam_app_id(state: &AppState, game_id: &str) -> CommandResult<Option<String>> {
    Ok(sqlx::query_scalar!(
        "SELECT external_id FROM game_sources WHERE game_id = ? AND store = 'steam' LIMIT 1",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?)
}

pub async fn check(state: &AppState, game_id: &str) -> CommandResult<RunCheck> {
    let hardware = tokio::task::spawn_blocking(crate::hardware::cached).await?;
    let platform = crate::launch::game_platform(state, game_id).await?;
    let (source, items) = if platform == patina_core::platform::Platform::Pc {
        match steam_app_id(state, game_id).await? {
            Some(app_id) => {
                let body = steam_store::fetch_details(&state.http, &app_id, "english")
                    .await
                    .map_err(CommandError::from)?;
                match steam_store::parse_requirements(&app_id, &body).map_err(CommandError::from)? {
                    Some(requirements) => (
                        Some(CheckSource::Steam),
                        steam_items(&requirements, hardware),
                    ),
                    None => (None, Vec::new()),
                }
            }
            None => (None, Vec::new()),
        }
    } else {
        let options = crate::library::load_launch_options(&state.pool, game_id).await?;
        let (emulator, _) = crate::launch::game_emulator(state, game_id, &options).await?;
        match requirements::for_emulator(emulator.id) {
            Some(published) => (
                Some(CheckSource::Emulator {
                    emulator_id: emulator.id.to_owned(),
                    emulator_name: emulator.name.to_owned(),
                    url: published.source_url.to_owned(),
                }),
                emulator_items(&published.minimum, &published.recommended, hardware),
            ),
            None => (None, Vec::new()),
        }
    };
    let verdict = verdict(&items);
    Ok(RunCheck {
        source,
        items,
        verdict,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hardware(ram_gb: u64) -> HardwareInfo {
        HardwareInfo {
            cpu: "AMD Ryzen 7 5800X".to_owned(),
            cpu_threads: 16,
            ram_bytes: ram_gb << 30,
            gpu_name: Some("AMD Radeon RX 6800".to_owned()),
            gpu: None,
            preset: patina_core::emulator_data::HardwarePreset::HighEnd,
        }
    }

    fn line(label: &str, value: &str) -> RequirementLine {
        RequirementLine {
            label: label.to_owned(),
            value: value.to_owned(),
        }
    }

    #[test]
    fn memory_is_checked_and_the_rest_shown() {
        let requirements = StoreRequirements {
            minimum: vec![
                line("Processor", "Intel Core i5-4460"),
                line("Memory", "8 GB RAM"),
            ],
            recommended: vec![line("Memory", "16 GB RAM"), line("Sound Card", "Any")],
        };
        let items = steam_items(&requirements, &hardware(12));
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].mine.as_deref(), Some("AMD Ryzen 7 5800X"));
        assert_eq!(items[0].status, CheckStatus::Unknown);
        assert_eq!(items[1].status, CheckStatus::Minimum);
        assert_eq!(items[1].recommended.as_deref(), Some("16 GB RAM"));
        assert_eq!(items[2].kind, CheckKind::Other);
        assert_eq!(verdict(&items), CheckStatus::Minimum);
        // 15.5 GB visible of 16 GB installed meets 16 GB.
        assert_eq!(
            memory_status(31 << 29, Some(8 << 30), Some(16 << 30)),
            CheckStatus::Recommended
        );
        assert_eq!(
            memory_status(4 << 30, Some(8 << 30), None),
            CheckStatus::Below
        );
    }

    #[test]
    fn emulator_needs_are_checked() {
        let published = requirements::for_emulator("eden").unwrap();
        let items = emulator_items(&published.minimum, &published.recommended, &hardware(32));
        assert_eq!(items.len(), 2, "memory and threads");
        assert!(
            items
                .iter()
                .all(|item| item.status == CheckStatus::Recommended)
        );
        assert_eq!(threads_status(4, None, Some(6)), CheckStatus::Minimum);
        assert_eq!(threads_status(2, Some(4), Some(6)), CheckStatus::Below);
        assert_eq!(verdict(&[]), CheckStatus::Unknown);
    }
}
