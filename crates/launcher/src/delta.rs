//! Delta updates. Unchanged files of the installed build are hard-linked
//! into the new build; a changed large file is rebuilt from the chunks the
//! old file already has, plus HTTP ranges for the rest. Whatever goes
//! wrong, the file is downloaded whole instead.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use patina_core::api::{DepotGameDetail, DepotGameFile};
use patina_core::chunks::{Chunk, chunk_reader};
use patina_core::manifest::{GameManifest, MANIFEST_DIR, MANIFEST_FILE};

/// A file is fetched in at most this many ranges; closer ones are merged.
pub const MAX_RANGES_PER_FILE: usize = 32;

/// Lowercase relative path to the BLAKE3 of the installed build's files.
pub fn installed_checksums(target: &Path) -> HashMap<String, String> {
    let manifest = std::fs::read_to_string(target.join(MANIFEST_DIR).join(MANIFEST_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<GameManifest>(&text).ok());
    manifest
        .map(|manifest| {
            manifest
                .checksums
                .into_iter()
                .filter_map(|(path, checksum)| {
                    let hex = checksum.strip_prefix("blake3:")?.to_ascii_lowercase();
                    Some((path.replace('\\', "/").to_ascii_lowercase(), hex))
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn is_unchanged(file: &DepotGameFile, installed: &HashMap<String, String>) -> bool {
    installed
        .get(&file.path.to_ascii_lowercase())
        .is_some_and(|hex| *hex == file.blake3.to_ascii_lowercase())
}

/// What an update downloads at most: the files that changed.
pub fn changed_bytes(detail: &DepotGameDetail, installed: &HashMap<String, String>) -> u64 {
    detail
        .files
        .iter()
        .filter(|file| !is_unchanged(file, installed))
        .map(|file| u64::try_from(file.size_bytes).unwrap_or(0))
        .sum()
}

/// Blocking: links (or copies) an unchanged file into the new build and
/// checks it. `false` when it must be downloaded after all.
pub fn reuse_unchanged(old: &Path, destination: &Path, blake3: &str) -> std::io::Result<bool> {
    if !old.is_file() {
        return Ok(false);
    }
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if destination.exists() {
        std::fs::remove_file(destination)?;
    }
    if std::fs::hard_link(old, destination).is_err() {
        std::fs::copy(old, destination)?;
    }
    let mut hasher = blake3::Hasher::new();
    hasher.update_reader(std::fs::File::open(destination)?)?;
    if hasher.finalize().to_hex().as_str() == blake3.to_ascii_lowercase() {
        return Ok(true);
    }
    std::fs::remove_file(destination)?;
    Ok(false)
}

/// Blocking: the old file's chunks, with where each starts.
pub fn old_chunks(old: &Path) -> std::io::Result<HashMap<Chunk, u64>> {
    let chunked = chunk_reader(std::io::BufReader::new(std::fs::File::open(old)?))?;
    let mut offsets = HashMap::new();
    let mut offset = 0_u64;
    for chunk in chunked.chunks {
        offsets.entry(chunk).or_insert(offset);
        offset += u64::from(chunk.length);
    }
    Ok(offsets)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    /// Bytes the old file has at `source_offset`.
    Local { source_offset: u64, length: u64 },
    /// Bytes of the new file from `start`, fetched with one range.
    Remote { start: u64, length: u64 },
}

impl Segment {
    pub const fn length(&self) -> u64 {
        match self {
            Self::Local { length, .. } | Self::Remote { length, .. } => *length,
        }
    }
}

/// How to build the new file, in order, from the old file and ranges.
pub fn plan(new_chunks: &[Chunk], old: &HashMap<Chunk, u64>) -> Vec<Segment> {
    let mut segments: Vec<Segment> = Vec::new();
    let mut offset = 0_u64;
    for chunk in new_chunks {
        let length = u64::from(chunk.length);
        match (old.get(chunk), segments.last_mut()) {
            (
                Some(&source),
                Some(Segment::Local {
                    source_offset,
                    length: run,
                }),
            ) if *source_offset + *run == source => {
                *run += length;
            }
            (Some(&source), _) => segments.push(Segment::Local {
                source_offset: source,
                length,
            }),
            (None, Some(Segment::Remote { length: run, .. })) => *run += length,
            (None, _) => segments.push(Segment::Remote {
                start: offset,
                length,
            }),
        }
        offset += length;
    }
    merge_ranges(segments, MAX_RANGES_PER_FILE)
}

/// Merges the remote ranges with the least local data between them until at
/// most `max_ranges` are left: fewer requests for a few more bytes.
fn merge_ranges(mut segments: Vec<Segment>, max_ranges: usize) -> Vec<Segment> {
    let remote_count = |segments: &[Segment]| {
        segments
            .iter()
            .filter(|segment| matches!(segment, Segment::Remote { .. }))
            .count()
    };
    while remote_count(&segments) > max_ranges.max(1) {
        let remotes: Vec<usize> = segments
            .iter()
            .enumerate()
            .filter(|(_, segment)| matches!(segment, Segment::Remote { .. }))
            .map(|(index, _)| index)
            .collect();
        let Some((first, second)) = remotes
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .min_by_key(|(first, second)| {
                segments[first + 1..*second]
                    .iter()
                    .map(Segment::length)
                    .sum::<u64>()
            })
        else {
            break;
        };
        let Segment::Remote { start, .. } = segments[first] else {
            break;
        };
        let length: u64 = segments[first..=second].iter().map(Segment::length).sum();
        segments.splice(first..=second, [Segment::Remote { start, length }]);
    }
    segments
}

pub fn remote_bytes(segments: &[Segment]) -> u64 {
    segments
        .iter()
        .filter(|segment| matches!(segment, Segment::Remote { .. }))
        .map(Segment::length)
        .sum()
}

/// Blocking: writes the new file from the old one and the downloaded
/// ranges (stored one after another in `patch`), then checks its BLAKE3.
pub fn assemble(
    old: &Path,
    patch: &Path,
    segments: &[Segment],
    destination: &Path,
    blake3: &str,
) -> std::io::Result<bool> {
    let mut source = std::fs::File::open(old)?;
    let mut ranges = std::io::BufReader::new(std::fs::File::open(patch)?);
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut output = std::io::BufWriter::new(std::fs::File::create(destination)?);
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0_u8; 1024 * 1024];
    for segment in segments {
        let reader: &mut dyn Read = match segment {
            Segment::Local { source_offset, .. } => {
                source.seek(SeekFrom::Start(*source_offset))?;
                &mut source
            }
            Segment::Remote { .. } => &mut ranges,
        };
        let mut left = segment.length();
        while left > 0 {
            let take = usize::try_from(left.min(buffer.len() as u64)).unwrap_or(buffer.len());
            reader.read_exact(&mut buffer[..take])?;
            hasher.update(&buffer[..take]);
            output.write_all(&buffer[..take])?;
            left -= take as u64;
        }
    }
    output.flush()?;
    drop(output);
    if hasher.finalize().to_hex().as_str() == blake3.to_ascii_lowercase() {
        return Ok(true);
    }
    std::fs::remove_file(destination)?;
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(byte: u8, length: u32) -> Chunk {
        Chunk {
            length,
            hash: [byte; 32],
        }
    }

    #[test]
    fn plans_local_runs_and_remote_ranges() {
        let old: HashMap<Chunk, u64> = [(chunk(1, 10), 0), (chunk(2, 20), 10), (chunk(3, 5), 30)]
            .into_iter()
            .collect();
        let new = [
            chunk(9, 7),
            chunk(1, 10),
            chunk(2, 20),
            chunk(8, 3),
            chunk(3, 5),
        ];
        assert_eq!(
            plan(&new, &old),
            [
                Segment::Remote {
                    start: 0,
                    length: 7
                },
                Segment::Local {
                    source_offset: 0,
                    length: 30
                },
                Segment::Remote {
                    start: 37,
                    length: 3
                },
                Segment::Local {
                    source_offset: 30,
                    length: 5
                },
            ]
        );
    }

    #[test]
    fn merges_the_closest_ranges_first() {
        let segments = vec![
            Segment::Remote {
                start: 0,
                length: 1,
            },
            Segment::Local {
                source_offset: 0,
                length: 100,
            },
            Segment::Remote {
                start: 101,
                length: 1,
            },
            Segment::Local {
                source_offset: 100,
                length: 2,
            },
            Segment::Remote {
                start: 104,
                length: 1,
            },
        ];
        let merged = merge_ranges(segments, 2);
        assert_eq!(
            merged[2],
            Segment::Remote {
                start: 101,
                length: 4
            }
        );
        assert_eq!(merged.len(), 3);
        assert_eq!(remote_bytes(&merged), 5);
    }

    #[test]
    fn rebuilds_a_changed_file_from_the_old_one_and_a_patch() {
        let folder = tempfile::tempdir().unwrap();
        let old = folder.path().join("old.bin");
        let patch = folder.path().join("patch.bin");
        let new = folder.path().join("new.bin");
        std::fs::write(&old, b"hello world").unwrap();
        std::fs::write(&patch, b">> ").unwrap();
        let segments = [
            Segment::Remote {
                start: 0,
                length: 3,
            },
            Segment::Local {
                source_offset: 6,
                length: 5,
            },
        ];
        let expected = blake3::hash(b">> world").to_hex().to_string();
        assert!(assemble(&old, &patch, &segments, &new, &expected).unwrap());
        assert_eq!(std::fs::read(&new).unwrap(), b">> world");
        assert!(!assemble(&old, &patch, &segments, &new, &"0".repeat(64)).unwrap());
        assert!(!new.exists());
    }

    #[test]
    fn links_unchanged_files_and_refuses_changed_ones() {
        let folder = tempfile::tempdir().unwrap();
        let old = folder.path().join("game/data.pak");
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, b"level data").unwrap();
        let destination = folder.path().join("staging/data.pak");
        let hash = blake3::hash(b"level data").to_hex().to_string();
        assert!(reuse_unchanged(&old, &destination, &hash).unwrap());
        assert_eq!(std::fs::read(&destination).unwrap(), b"level data");
        assert!(!reuse_unchanged(&old, &destination, &"0".repeat(64)).unwrap());
        assert!(!reuse_unchanged(&folder.path().join("missing"), &destination, &hash).unwrap());
    }
}
