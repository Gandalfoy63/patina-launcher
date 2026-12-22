//! What an emulator needs, as its project publishes it, for the game page's
//! "Can I run it?" (section 8.14). Only numbers a computer can be checked
//! against are kept: memory, CPU threads and instruction sets. Emulators
//! whose project publishes none have none here.

/// Read on 2026-12-22.
const PCSX2_SOURCE: &str = "https://pcsx2.net/docs/setup/requirements";
const EDEN_SOURCE: &str = "https://eden-emu.dev/system-requirements";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstructionSet {
    Sse41,
    Avx2,
}

impl InstructionSet {
    pub fn name(self) -> &'static str {
        match self {
            Self::Sse41 => "SSE4.1",
            Self::Avx2 => "AVX2",
        }
    }

    /// Whether this computer's CPU has it.
    pub fn is_supported(self) -> bool {
        #[cfg(target_arch = "x86_64")]
        {
            match self {
                Self::Sse41 => std::arch::is_x86_feature_detected!("sse4.1"),
                Self::Avx2 => std::arch::is_x86_feature_detected!("avx2"),
            }
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            false
        }
    }
}

/// One tier of a published list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tier {
    pub ram_gb: Option<u32>,
    pub cpu_threads: Option<u32>,
    pub instruction_set: Option<InstructionSet>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Requirements {
    pub minimum: Tier,
    pub recommended: Tier,
    pub source_url: &'static str,
}

pub fn for_emulator(emulator_id: &str) -> Option<Requirements> {
    match emulator_id {
        // Minimum: SSE4.1, two cores with SMT, 8 GB. Moderate: AVX2, four
        // cores, 16 GB.
        "pcsx2" => Some(Requirements {
            minimum: Tier {
                ram_gb: Some(8),
                cpu_threads: Some(4),
                instruction_set: Some(InstructionSet::Sse41),
            },
            recommended: Tier {
                ram_gb: Some(16),
                cpu_threads: Some(4),
                instruction_set: Some(InstructionSet::Avx2),
            },
            source_url: PCSX2_SOURCE,
        }),
        // 8 GB minimum on desktops, 16 GB recommended, and "6 threads or
        // more is highly recommended".
        "eden" => Some(Requirements {
            minimum: Tier {
                ram_gb: Some(8),
                cpu_threads: None,
                instruction_set: None,
            },
            recommended: Tier {
                ram_gb: Some(16),
                cpu_threads: Some(6),
                instruction_set: None,
            },
            source_url: EDEN_SOURCE,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_published_lists_are_known() {
        assert!(for_emulator("pcsx2").is_some());
        assert!(for_emulator("eden").is_some());
        assert!(for_emulator("ryubing").is_none());
        let pcsx2 = for_emulator("pcsx2").unwrap();
        assert!(pcsx2.minimum.ram_gb <= pcsx2.recommended.ram_gb);
    }
}
