//! ROM patches (section 8.16): fan translations and romhacks in IPS, BPS,
//! UPS and xdelta (VCDIFF), applied to a copy of the game. The original
//! file is only ever read.
//!
//! BPS and UPS carry the CRC-32 of the ROM they were made for and of their
//! result, so a wrong base ROM is refused and a bad result never stays. IPS
//! and xdelta carry no such check: Patina records the ROM's CRC-32 when the
//! patch is attached and refuses a different file later.
//!
//! Patches are untrusted input: every length is checked against the patch
//! and the result size before anything is allocated.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatchFormat {
    Ips,
    Bps,
    Ups,
    Xdelta,
}

impl PatchFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            PatchFormat::Ips => "ips",
            PatchFormat::Bps => "bps",
            PatchFormat::Ups => "ups",
            PatchFormat::Xdelta => "xdelta",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "ips" => Some(PatchFormat::Ips),
            "bps" => Some(PatchFormat::Bps),
            "ups" => Some(PatchFormat::Ups),
            "xdelta" => Some(PatchFormat::Xdelta),
            _ => None,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PatchError {
    #[error("the file is not an IPS, BPS, UPS or xdelta patch")]
    UnknownFormat,
    #[error("the patch is damaged: {0}")]
    Damaged(&'static str),
    #[error("the patch is for a different version of the game")]
    WrongBaseRom,
    #[error("the patched game does not match the patch's checksum")]
    WrongResult,
    #[error("the patch or the game is too large to patch")]
    TooLarge,
    #[error("the xdelta patch uses a compression Patina cannot read: {0}")]
    Unsupported(String),
    #[error("could not read or write the game: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, PatchError>;

/// IPS, BPS and UPS are patched in memory: they are made for cartridge
/// games. Larger games take xdelta, which streams.
pub const MAX_IN_MEMORY_BYTES: u64 = 512 * 1024 * 1024;
/// A patch file larger than this is refused outright.
pub const MAX_PATCH_BYTES: u64 = 2 * 1024 * 1024 * 1024;

const IPS_MAGIC: &[u8] = b"PATCH";
const IPS_END: &[u8; 3] = b"EOF";
const BPS_MAGIC: &[u8] = b"BPS1";
const UPS_MAGIC: &[u8] = b"UPS1";
const VCDIFF_MAGIC: &[u8] = &[0xD6, 0xC3, 0xC4];
/// Source CRC-32, target CRC-32, patch CRC-32.
const FOOTER_BYTES: usize = 12;

/// The format from the patch's first bytes.
pub fn detect(start: &[u8]) -> Option<PatchFormat> {
    if start.starts_with(IPS_MAGIC) {
        Some(PatchFormat::Ips)
    } else if start.starts_with(BPS_MAGIC) {
        Some(PatchFormat::Bps)
    } else if start.starts_with(UPS_MAGIC) {
        Some(PatchFormat::Ups)
    } else if start.starts_with(VCDIFF_MAGIC) {
        Some(PatchFormat::Xdelta)
    } else {
        None
    }
}

/// What a patch says about the ROM it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PatchCheck {
    pub format: PatchFormat,
    /// BPS and UPS: the CRC-32 of the ROM the patch was made for.
    pub source_crc32: Option<u32>,
}

/// Reads and checks a patch file: its format, its own checksum (BPS, UPS)
/// and, for xdelta, that every window fits in the file.
pub fn inspect(patch: &Path) -> Result<PatchCheck> {
    let size = std::fs::metadata(patch)?.len();
    if size > MAX_PATCH_BYTES {
        return Err(PatchError::TooLarge);
    }
    let mut start = [0_u8; 5];
    let read = File::open(patch)?.read(&mut start)?;
    let format = detect(&start[..read]).ok_or(PatchError::UnknownFormat)?;
    match format {
        PatchFormat::Ips => {
            check_in_memory_size(size)?;
            parse_ips(&std::fs::read(patch)?)?;
            Ok(PatchCheck {
                format,
                source_crc32: None,
            })
        }
        PatchFormat::Bps | PatchFormat::Ups => {
            check_in_memory_size(size)?;
            let bytes = std::fs::read(patch)?;
            let footer = footer(&bytes)?;
            Ok(PatchCheck {
                format,
                source_crc32: Some(footer.source),
            })
        }
        PatchFormat::Xdelta => {
            check_vcdiff(patch, size)?;
            Ok(PatchCheck {
                format,
                source_crc32: None,
            })
        }
    }
}

fn check_in_memory_size(size: u64) -> Result<()> {
    if size > MAX_IN_MEMORY_BYTES {
        return Err(PatchError::TooLarge);
    }
    Ok(())
}

/// The CRC-32 of a file, read in pieces.
pub fn crc32_of(path: &Path) -> Result<u32> {
    let mut file = File::open(path)?;
    let mut hasher = crc32fast::Hasher::new();
    let mut buffer = vec![0_u8; 256 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok(hasher.finalize());
        }
        hasher.update(&buffer[..read]);
    }
}

/// Writes `rom` patched by `patch` to `output`, through a temporary file
/// beside it, so a failed patch never leaves a half-written game.
pub fn apply(rom: &Path, patch: &Path, output: &Path) -> Result<()> {
    let check = inspect(patch)?;
    let partial = output.with_extension("patching");
    let result = match check.format {
        PatchFormat::Xdelta => apply_vcdiff(rom, patch, &partial),
        format => apply_in_memory(format, rom, patch, &partial),
    };
    if let Err(error) = result {
        let _ = std::fs::remove_file(&partial);
        return Err(error);
    }
    std::fs::rename(&partial, output)?;
    Ok(())
}

fn apply_in_memory(format: PatchFormat, rom: &Path, patch: &Path, output: &Path) -> Result<()> {
    check_in_memory_size(std::fs::metadata(rom)?.len())?;
    let source = std::fs::read(rom)?;
    let patch = std::fs::read(patch)?;
    let target = match format {
        PatchFormat::Ips => apply_ips(&source, &parse_ips(&patch)?),
        PatchFormat::Bps => apply_bps(&source, &patch)?,
        PatchFormat::Ups => apply_ups(&source, &patch)?,
        PatchFormat::Xdelta => unreachable!("xdelta streams"),
    };
    std::fs::write(output, target)?;
    Ok(())
}

// IPS: "PATCH", records of a 3-byte offset and a 2-byte length (a length of
// 0 is a run: 2-byte count and one byte), "EOF", then an optional 3-byte
// size to cut the result to.

#[derive(Debug, PartialEq, Eq)]
enum IpsRecord {
    Bytes {
        offset: usize,
        bytes: Vec<u8>,
    },
    Run {
        offset: usize,
        count: usize,
        value: u8,
    },
}

#[derive(Debug, PartialEq, Eq)]
struct IpsPatch {
    records: Vec<IpsRecord>,
    truncate: Option<usize>,
}

struct Reader<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8], position: usize) -> Self {
        Self { bytes, position }
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let end = self
            .position
            .checked_add(count)
            .filter(|end| *end <= self.bytes.len())
            .ok_or(PatchError::Damaged("it ends too early"))?;
        let taken = &self.bytes[self.position..end];
        self.position = end;
        Ok(taken)
    }

    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn big_endian(&mut self, count: usize) -> Result<usize> {
        Ok(self
            .take(count)?
            .iter()
            .fold(0, |value, byte| (value << 8) | usize::from(*byte)))
    }

    /// BPS and UPS numbers: 7 bits a byte, the last byte has its top bit set,
    /// and each further byte adds one more step so every number has one form.
    fn number(&mut self) -> Result<u64> {
        let mut value: u64 = 0;
        let mut shift: u64 = 1;
        loop {
            let byte = self.byte()?;
            value = u64::from(byte & 0x7F)
                .checked_mul(shift)
                .and_then(|part| value.checked_add(part))
                .ok_or(PatchError::Damaged("a number is too large"))?;
            if byte & 0x80 != 0 {
                return Ok(value);
            }
            shift = shift
                .checked_mul(128)
                .ok_or(PatchError::Damaged("a number is too large"))?;
            value = value
                .checked_add(shift)
                .ok_or(PatchError::Damaged("a number is too large"))?;
        }
    }

    fn size(&mut self) -> Result<usize> {
        let value = self.number()?;
        if value > MAX_IN_MEMORY_BYTES {
            return Err(PatchError::TooLarge);
        }
        usize::try_from(value).map_err(|_| PatchError::TooLarge)
    }

    fn remaining(&self) -> usize {
        self.bytes.len() - self.position
    }
}

fn parse_ips(patch: &[u8]) -> Result<IpsPatch> {
    let mut reader = Reader::new(patch, IPS_MAGIC.len());
    if !patch.starts_with(IPS_MAGIC) {
        return Err(PatchError::UnknownFormat);
    }
    let mut records = Vec::new();
    loop {
        let offset_bytes = reader.take(3)?;
        if offset_bytes == IPS_END {
            break;
        }
        let offset = offset_bytes
            .iter()
            .fold(0, |value, byte| (value << 8) | usize::from(*byte));
        let length = reader.big_endian(2)?;
        if length == 0 {
            let count = reader.big_endian(2)?;
            let value = reader.byte()?;
            records.push(IpsRecord::Run {
                offset,
                count,
                value,
            });
        } else {
            records.push(IpsRecord::Bytes {
                offset,
                bytes: reader.take(length)?.to_vec(),
            });
        }
    }
    let truncate = match reader.remaining() {
        0 => None,
        3 => Some(reader.big_endian(3)?),
        _ => return Err(PatchError::Damaged("unexpected bytes after the end")),
    };
    Ok(IpsPatch { records, truncate })
}

fn apply_ips(source: &[u8], patch: &IpsPatch) -> Vec<u8> {
    let mut target = source.to_vec();
    let mut write = |offset: usize, bytes: &[u8]| {
        let end = offset + bytes.len();
        if target.len() < end {
            target.resize(end, 0);
        }
        target[offset..end].copy_from_slice(bytes);
    };
    // IPS offsets are 24 bits and lengths 16 bits, so nothing here can
    // grow past 16 MiB.
    for record in &patch.records {
        match record {
            IpsRecord::Bytes { offset, bytes } => write(*offset, bytes),
            IpsRecord::Run {
                offset,
                count,
                value,
            } => write(*offset, &vec![*value; *count]),
        }
    }
    if let Some(size) = patch.truncate {
        target.truncate(size);
    }
    target
}

struct Footer {
    source: u32,
    target: u32,
}

fn read_le_u32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes.try_into().expect("four bytes"))
}

/// BPS and UPS end with three CRC-32s; the last covers the patch itself.
fn footer(patch: &[u8]) -> Result<Footer> {
    if patch.len() < 4 + FOOTER_BYTES {
        return Err(PatchError::Damaged("it ends too early"));
    }
    let start = patch.len() - FOOTER_BYTES;
    let patch_crc = read_le_u32(&patch[start + 8..]);
    if crc32fast::hash(&patch[..patch.len() - 4]) != patch_crc {
        return Err(PatchError::Damaged("its checksum does not match"));
    }
    Ok(Footer {
        source: read_le_u32(&patch[start..start + 4]),
        target: read_le_u32(&patch[start + 4..start + 8]),
    })
}

fn check_source(source: &[u8], footer: &Footer) -> Result<()> {
    if crc32fast::hash(source) != footer.source {
        return Err(PatchError::WrongBaseRom);
    }
    Ok(())
}

fn check_target(target: &[u8], footer: &Footer) -> Result<()> {
    if crc32fast::hash(target) != footer.target {
        return Err(PatchError::WrongResult);
    }
    Ok(())
}

// BPS: "BPS1", source size, target size, metadata, then actions until the
// footer. Each action is a number: its low 2 bits the kind, the rest the
// length minus one.

const BPS_SOURCE_READ: u64 = 0;
const BPS_TARGET_READ: u64 = 1;
const BPS_SOURCE_COPY: u64 = 2;

fn apply_bps(source: &[u8], patch: &[u8]) -> Result<Vec<u8>> {
    let footer = footer(patch)?;
    check_source(source, &footer)?;
    let body = &patch[..patch.len() - FOOTER_BYTES];
    let mut reader = Reader::new(body, BPS_MAGIC.len());
    let source_size = reader.size()?;
    let target_size = reader.size()?;
    if source_size != source.len() {
        return Err(PatchError::WrongBaseRom);
    }
    let metadata_size = reader.size()?;
    reader.take(metadata_size)?;
    let mut target: Vec<u8> = Vec::with_capacity(target_size);
    let mut source_offset: i64 = 0;
    let mut target_offset: i64 = 0;
    let damaged = || PatchError::Damaged("an action reaches outside the game");
    while reader.remaining() > 0 {
        let action = reader.number()?;
        let length = usize::try_from((action >> 2) + 1).map_err(|_| PatchError::TooLarge)?;
        if target.len() + length > target_size {
            return Err(damaged());
        }
        match action & 3 {
            BPS_SOURCE_READ => {
                let start = target.len();
                let bytes = source.get(start..start + length).ok_or_else(damaged)?;
                target.extend_from_slice(bytes);
            }
            BPS_TARGET_READ => target.extend_from_slice(reader.take(length)?),
            kind => {
                let step = reader.number()?;
                let distance = i64::try_from(step >> 1).map_err(|_| damaged())?;
                let delta = if step & 1 == 1 { -distance } else { distance };
                let offset = if kind == BPS_SOURCE_COPY {
                    &mut source_offset
                } else {
                    &mut target_offset
                };
                *offset = offset.checked_add(delta).ok_or_else(damaged)?;
                let start = usize::try_from(*offset).map_err(|_| damaged())?;
                if kind == BPS_SOURCE_COPY {
                    let bytes = source.get(start..start + length).ok_or_else(damaged)?;
                    target.extend_from_slice(bytes);
                } else {
                    // A target copy may overlap what it writes: byte by byte.
                    if start >= target.len() {
                        return Err(damaged());
                    }
                    for index in start..start + length {
                        let byte = target[index];
                        target.push(byte);
                    }
                }
                *offset += i64::try_from(length).map_err(|_| damaged())?;
            }
        }
    }
    if target.len() != target_size {
        return Err(PatchError::Damaged("the result has the wrong size"));
    }
    check_target(&target, &footer)?;
    Ok(target)
}

// UPS: "UPS1", source size, target size, then records of a gap to skip and
// bytes to XOR with the source up to a zero, until the footer.

fn apply_ups(source: &[u8], patch: &[u8]) -> Result<Vec<u8>> {
    let footer = footer(patch)?;
    check_source(source, &footer)?;
    let body = &patch[..patch.len() - FOOTER_BYTES];
    let mut reader = Reader::new(body, UPS_MAGIC.len());
    let source_size = reader.size()?;
    let target_size = reader.size()?;
    if source_size != source.len() {
        return Err(PatchError::WrongBaseRom);
    }
    let mut target = source.to_vec();
    target.resize(target_size, 0);
    let mut position: usize = 0;
    while reader.remaining() > 0 {
        let gap = usize::try_from(reader.number()?).map_err(|_| PatchError::TooLarge)?;
        position = position
            .checked_add(gap)
            .ok_or(PatchError::Damaged("a record reaches outside the game"))?;
        loop {
            let byte = reader.byte()?;
            if byte == 0 {
                position += 1;
                break;
            }
            let slot = target
                .get_mut(position)
                .ok_or(PatchError::Damaged("a record reaches outside the game"))?;
            *slot ^= byte;
            position += 1;
        }
    }
    check_target(&target, &footer)?;
    Ok(target)
}

// xdelta: VCDIFF, decoded one window at a time (16 MiB at most each) from
// the ROM on disk to the output file.

/// RFC 3284 header bits.
const VCD_SECONDARY: u8 = 0x01;
const VCD_CODETABLE: u8 = 0x02;
const VCD_APPHEADER: u8 = 0x04;
/// A VCDIFF number never needs more than this many bytes for 64 bits.
const MAX_VCDIFF_NUMBER_BYTES: usize = 10;

/// A VCDIFF number: 7 bits a byte, most significant first, the top bit set
/// on every byte but the last.
fn vcdiff_number(reader: &mut impl Read) -> Result<u64> {
    let mut value: u64 = 0;
    for _ in 0..MAX_VCDIFF_NUMBER_BYTES {
        let mut byte = [0_u8; 1];
        reader.read_exact(&mut byte)?;
        value = value
            .checked_mul(128)
            .ok_or(PatchError::Damaged("a number is too large"))?
            | u64::from(byte[0] & 0x7F);
        if byte[0] & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(PatchError::Damaged("a number is too large"))
}

/// The application header's length (xdelta keeps file names there), read
/// before the decoder sizes a buffer from it.
fn check_vcdiff_application_header(patch: &Path, size: u64) -> Result<()> {
    let mut reader = BufReader::new(File::open(patch)?);
    let mut start = [0_u8; 5];
    reader.read_exact(&mut start)?;
    let indicator = start[4];
    if indicator & VCD_SECONDARY != 0 {
        let mut id = [0_u8; 1];
        reader.read_exact(&mut id)?;
    }
    if indicator & VCD_CODETABLE != 0 {
        return Err(PatchError::Unsupported("a custom code table".to_owned()));
    }
    if indicator & VCD_APPHEADER != 0 && vcdiff_number(&mut reader)? > size {
        return Err(PatchError::Damaged("its header is longer than the patch"));
    }
    Ok(())
}

/// Walks the patch's window headers and refuses a section longer than the
/// file, before the decoder sizes a buffer from it.
fn check_vcdiff(patch: &Path, size: u64) -> Result<()> {
    use oxidelta::vcdiff::header::{FileHeader, WindowHeader};
    check_vcdiff_application_header(patch, size)?;
    let mut reader = BufReader::new(File::open(patch)?);
    let header = FileHeader::decode(&mut reader)
        .map_err(|_| PatchError::Damaged("its header is not readable"))?;
    if let Some(id) = header.secondary_id
        && id != oxidelta::vcdiff::header::VCD_LZMA_ID
    {
        return Err(PatchError::Unsupported(format!(
            "secondary compressor {id}"
        )));
    }
    loop {
        let window = WindowHeader::decode(&mut reader)
            .map_err(|_| PatchError::Damaged("a window header is not readable"))?;
        let Some(window) = window else {
            return Ok(());
        };
        let sections = window
            .data_len
            .checked_add(window.inst_len)
            .and_then(|total| total.checked_add(window.addr_len))
            .ok_or(PatchError::Damaged("a window is too large"))?;
        let position = reader.stream_position()?;
        if sections > size.saturating_sub(position) {
            return Err(PatchError::Damaged("a window is longer than the patch"));
        }
        let skip = i64::try_from(sections).map_err(|_| PatchError::TooLarge)?;
        reader.seek_relative(skip)?;
    }
}

/// The ROM on disk as the decoder's source.
struct FileSource {
    file: File,
    length: u64,
}

impl oxidelta::vcdiff::decoder::SourceProvider for FileSource {
    fn read_source(
        &mut self,
        offset: u64,
        buffer: &mut [u8],
    ) -> std::result::Result<usize, oxidelta::vcdiff::decoder::DecodeError> {
        if offset >= self.length {
            return Ok(0);
        }
        self.file
            .seek(SeekFrom::Start(offset))
            .map_err(oxidelta::vcdiff::decoder::DecodeError::Io)?;
        let mut filled = 0;
        while filled < buffer.len() {
            let read = self
                .file
                .read(&mut buffer[filled..])
                .map_err(oxidelta::vcdiff::decoder::DecodeError::Io)?;
            if read == 0 {
                break;
            }
            filled += read;
        }
        Ok(filled)
    }

    fn source_len(&self) -> Option<u64> {
        Some(self.length)
    }
}

fn apply_vcdiff(rom: &Path, patch: &Path, output: &Path) -> Result<()> {
    use oxidelta::vcdiff::decoder::{DecodeError, StreamDecoder};
    let file = File::open(rom)?;
    let length = file.metadata()?.len();
    let mut source = FileSource { file, length };
    let mut decoder = StreamDecoder::new(BufReader::new(File::open(patch)?), true);
    let mut writer = BufWriter::new(File::create(output)?);
    let mut window = Vec::new();
    loop {
        // A target window copies only from itself, so each is written out
        // and dropped before the next.
        window.clear();
        let has_more =
            decoder
                .decode_window(&mut source, &mut window)
                .map_err(|error| match error {
                    DecodeError::Io(error) => PatchError::Io(error),
                    // A COPY past the source or a bad window checksum: the
                    // patch was made from another file.
                    DecodeError::ChecksumMismatch { .. } => PatchError::WrongBaseRom,
                    DecodeError::InvalidInput(_) => PatchError::WrongBaseRom,
                    DecodeError::Unsupported(what) => PatchError::Unsupported(what),
                })?;
        if !has_more {
            break;
        }
        writer.write_all(&window)?;
    }
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A BPS or UPS number, the inverse of `Reader::number`.
    fn number(mut value: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let low = (value & 0x7F) as u8;
            value >>= 7;
            if value == 0 {
                out.push(0x80 | low);
                return out;
            }
            out.push(low);
            value -= 1;
        }
    }

    fn with_footer(mut body: Vec<u8>, source: &[u8], target: &[u8]) -> Vec<u8> {
        body.extend_from_slice(&crc32fast::hash(source).to_le_bytes());
        body.extend_from_slice(&crc32fast::hash(target).to_le_bytes());
        let patch_crc = crc32fast::hash(&body);
        body.extend_from_slice(&patch_crc.to_le_bytes());
        body
    }

    #[test]
    fn numbers_read_back() {
        for value in [0, 1, 127, 128, 255, 16_511, 16_512, 1 << 30] {
            let bytes = number(value);
            assert_eq!(Reader::new(&bytes, 0).number().unwrap(), value, "{value}");
        }
    }

    #[test]
    fn ips_writes_records_runs_and_grows_the_game() {
        let mut patch = b"PATCH".to_vec();
        patch.extend_from_slice(&[0, 0, 1, 0, 2, b'X', b'Y']);
        patch.extend_from_slice(&[0, 0, 6, 0, 0, 0, 3, b'Z']);
        patch.extend_from_slice(b"EOF");
        let source = b"abcdef";
        let parsed = parse_ips(&patch).unwrap();
        assert_eq!(apply_ips(source, &parsed), b"aXYdefZZZ");
        // A size after EOF cuts the result.
        patch.extend_from_slice(&[0, 0, 4]);
        assert_eq!(apply_ips(source, &parse_ips(&patch).unwrap()), b"aXYd");
        // A record running past the end of the patch is refused.
        let damaged = b"PATCH\x00\x00\x01\x00\x09XY".to_vec();
        assert!(matches!(parse_ips(&damaged), Err(PatchError::Damaged(_))));
    }

    #[test]
    fn ups_xors_the_changed_bytes_and_checks_both_roms() {
        let source = b"Hello, world";
        let target = b"Hello, Patina!";
        let mut body = b"UPS1".to_vec();
        body.extend(number(source.len() as u64));
        body.extend(number(target.len() as u64));
        // Skip "Hello, ", XOR the rest up to the end of the target.
        body.extend(number(7));
        for (index, wanted) in target.iter().enumerate().skip(7) {
            let original = source.get(index).copied().unwrap_or(0);
            let changed = original ^ wanted;
            assert_ne!(changed, 0);
            body.push(changed);
        }
        body.push(0);
        let patch = with_footer(body, source, target);
        assert_eq!(apply_ups(source, &patch).unwrap(), target);
        assert!(matches!(
            apply_ups(b"Hello, there", &patch),
            Err(PatchError::WrongBaseRom)
        ));
    }

    #[test]
    fn bps_reads_copies_and_checks_the_result() {
        let source = b"ABCDEFGH";
        let target = b"ABCDxyxyxyGH";
        let mut body = b"BPS1".to_vec();
        body.extend(number(source.len() as u64));
        body.extend(number(target.len() as u64));
        body.extend(number(0));
        let action = |kind: u64, length: u64| number(((length - 1) << 2) | kind);
        // "ABCD" from the source, "xy" from the patch, "xyxy" from the
        // target itself (overlapping), "GH" by source copy at offset 10.
        body.extend(action(0, 4));
        body.extend(action(1, 2));
        body.extend_from_slice(b"xy");
        body.extend(action(3, 4));
        body.extend(number(4 << 1));
        body.extend(action(2, 2));
        body.extend(number(6 << 1));
        let patch = with_footer(body, source, target);
        assert_eq!(apply_bps(source, &patch).unwrap(), target);
        assert!(matches!(
            apply_bps(b"ABCDEFGX", &patch),
            Err(PatchError::WrongBaseRom)
        ));
        let mut corrupted = patch.clone();
        corrupted[8] ^= 1;
        assert!(matches!(
            apply_bps(source, &corrupted),
            Err(PatchError::Damaged(_))
        ));
    }

    #[test]
    fn xdelta_streams_from_the_rom_to_a_new_file() {
        let folder = tempfile::tempdir().unwrap();
        let source: Vec<u8> = (0..200_000_u32).map(|value| (value % 251) as u8).collect();
        let mut target = source.clone();
        target[1000..1010].copy_from_slice(b"translated");
        target.extend_from_slice(b"new ending");
        let mut delta = Vec::new();
        oxidelta::engine::encode(&source, &target, &mut delta).unwrap();
        let rom = folder.path().join("game.iso");
        let patch = folder.path().join("fix.xdelta");
        let output = folder.path().join("game (patched).iso");
        std::fs::write(&rom, &source).unwrap();
        std::fs::write(&patch, &delta).unwrap();
        assert_eq!(inspect(&patch).unwrap().format, PatchFormat::Xdelta);
        apply(&rom, &patch, &output).unwrap();
        assert_eq!(std::fs::read(&output).unwrap(), target);
        assert_eq!(std::fs::read(&rom).unwrap(), source);
    }

    #[test]
    fn xdelta_windows_longer_than_the_patch_are_refused() {
        let folder = tempfile::tempdir().unwrap();
        let mut delta = Vec::new();
        oxidelta::engine::encode(b"source", b"target", &mut delta).unwrap();
        // Cut the patch inside its first window.
        delta.truncate(delta.len() - 3);
        let patch = folder.path().join("cut.xdelta");
        std::fs::write(&patch, &delta).unwrap();
        assert!(matches!(inspect(&patch), Err(PatchError::Damaged(_))));
    }

    #[test]
    fn an_xdelta_header_claiming_more_than_the_patch_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        // Magic, an application header flag, then a length of 2^62.
        let mut delta = vec![0xD6, 0xC3, 0xC4, 0x00, VCD_APPHEADER];
        delta.extend_from_slice(&[0xC0, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00]);
        let patch = folder.path().join("huge.xdelta");
        std::fs::write(&patch, &delta).unwrap();
        assert!(matches!(inspect(&patch), Err(PatchError::Damaged(_))));
    }

    #[test]
    fn unknown_files_are_not_patches() {
        assert_eq!(detect(b"NES\x1a"), None);
        assert_eq!(detect(b"PATCH"), Some(PatchFormat::Ips));
        assert_eq!(detect(&[0xD6, 0xC3, 0xC4, 0]), Some(PatchFormat::Xdelta));
    }
}
