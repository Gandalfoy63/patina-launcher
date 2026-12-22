//! Hash identification of ROMs against imported No-Intro and Redump DATs.
//!
//! Runs in the background after a scan. Hashing a disc image reads all of it,
//! so it only runs when at least one DAT is imported, and hashes are kept
//! until the file's size or date changes.

use std::io::BufReader;
use std::path::{Path, PathBuf};

use patina_importers::{dat, hashing};
use serde::Serialize;
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::import::LIBRARY_CHANGED_EVENT;
use crate::state::AppState;

/// Switch dumps have no DATs and are many gigabytes: never hashed.
const UNHASHED_FORMATS: &[&str] = &["nsp", "xci", "nsz", "xcz"];
/// A DAT inside a zip is small text; anything bigger is not a DAT.
const MAX_DAT_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DatFile {
    #[ts(type = "number")]
    pub id: i64,
    pub file_name: String,
    pub system: String,
    #[ts(type = "number")]
    pub entry_count: i64,
    #[ts(type = "number")]
    pub imported_at: i64,
}

pub async fn list_dats(pool: &SqlitePool) -> CommandResult<Vec<DatFile>> {
    Ok(sqlx::query_as!(
        DatFile,
        r#"SELECT id AS "id!", file_name, system, entry_count, imported_at FROM dat_files ORDER BY system"#
    )
    .fetch_all(pool)
    .await?)
}

/// Imports a `.dat` file, or every `.dat` inside a `.zip`. A file with the same
/// name replaces the earlier import.
pub async fn import_dat(pool: &SqlitePool, path: PathBuf) -> CommandResult<Vec<DatFile>> {
    let parsed = tokio::task::spawn_blocking(move || read_dats(&path)).await??;
    if parsed.is_empty() {
        return Err(CommandError::new(ErrorCode::WrongFile, "no DAT file found"));
    }
    let now = now_seconds();
    for (file_name, dat) in parsed {
        let mut transaction = pool.begin().await?;
        sqlx::query!("DELETE FROM dat_files WHERE file_name = ?", file_name)
            .execute(&mut *transaction)
            .await?;
        let count = i64::try_from(dat.entries.len()).unwrap_or(i64::MAX);
        let dat_id = sqlx::query!(
            "INSERT INTO dat_files (file_name, system, entry_count, imported_at) VALUES (?, ?, ?, ?)",
            file_name,
            dat.system,
            count,
            now
        )
        .execute(&mut *transaction)
        .await?
        .last_insert_rowid();
        for entry in &dat.entries {
            let size = entry.size.and_then(|size| i64::try_from(size).ok());
            sqlx::query!(
                "INSERT INTO dat_entries (dat_id, game, file_name, size, crc32, sha1, serial) VALUES (?, ?, ?, ?, ?, ?, ?)",
                dat_id,
                entry.game,
                entry.file_name,
                size,
                entry.crc32,
                entry.sha1,
                entry.serial
            )
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
    }
    list_dats(pool).await
}

pub async fn remove_dat(pool: &SqlitePool, id: i64) -> CommandResult<Vec<DatFile>> {
    sqlx::query!("DELETE FROM dat_files WHERE id = ?", id)
        .execute(pool)
        .await?;
    list_dats(pool).await
}

fn read_dats(path: &Path) -> CommandResult<Vec<(String, dat::Dat)>> {
    let wrong = || CommandError::new(ErrorCode::WrongFile, "not a DAT file");
    let is_zip = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"));
    if !is_zip {
        let file = std::fs::File::open(path)?;
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let parsed = dat::parse(BufReader::new(file)).map_err(|_| wrong())?;
        return Ok(vec![(name, parsed)]);
    }
    let file = std::fs::File::open(path)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|_| wrong())?;
    let mut dats = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|_| wrong())?;
        let name = entry.name().map_err(|_| wrong())?.into_owned();
        if entry.is_dir()
            || !name.to_ascii_lowercase().ends_with(".dat")
            || entry.size() > MAX_DAT_BYTES
        {
            continue;
        }
        let file_name = name.rsplit('/').next().unwrap_or(&name).to_owned();
        let reader = BufReader::new(std::io::Read::take(entry, MAX_DAT_BYTES));
        dats.push((file_name, dat::parse(reader).map_err(|_| wrong())?));
    }
    Ok(dats)
}

struct RomRow {
    id: i64,
    launch_target: String,
    file_format: Option<String>,
}

/// Hashes ROMs that are not identified yet and records their verified name.
pub async fn identify_all(app: &AppHandle) -> CommandResult<u32> {
    let identified = identify_pending(&app.state::<AppState>().pool).await?;
    if identified > 0 {
        let _ = app.emit(LIBRARY_CHANGED_EVENT, ());
    }
    Ok(identified)
}

pub async fn identify_pending(pool: &SqlitePool) -> CommandResult<u32> {
    let dat_count = sqlx::query_scalar!(r#"SELECT count(*) AS "count!: i64" FROM dat_files"#)
        .fetch_one(pool)
        .await?;
    if dat_count == 0 {
        return Ok(0);
    }
    let rows = sqlx::query_as!(
        RomRow,
        r#"SELECT id AS "id!", launch_target AS "launch_target!", file_format FROM game_sources
           WHERE launch_kind = 'rom' AND is_installed = 1 AND verified_name IS NULL AND launch_target IS NOT NULL"#
    )
    .fetch_all(pool)
    .await?;

    let mut identified = 0;
    for row in rows {
        let format = row.file_format.clone().unwrap_or_default();
        if UNHASHED_FORMATS.contains(&format.as_str()) {
            continue;
        }
        let file = hash_target(Path::new(&row.launch_target), &format);
        let hashes = match cached_or_fresh_hashes(pool, &file).await {
            Ok(hashes) => hashes,
            Err(error) => {
                tracing::debug!(%error, "could not hash a ROM");
                continue;
            }
        };
        let name = match_dat(pool, &hashes).await?;
        if let Some(name) = name {
            sqlx::query!(
                "UPDATE game_sources SET verified_name = ? WHERE id = ?",
                name,
                row.id
            )
            .execute(pool)
            .await?;
            identified += 1;
        }
    }
    Ok(identified)
}

/// The file whose hash the DATs list: the first track of a cue sheet.
fn hash_target(path: &Path, format: &str) -> PathBuf {
    if format != "cue" {
        return path.to_path_buf();
    }
    let first_track = std::fs::read_to_string(path).ok().and_then(|text| {
        text.lines().find_map(|line| {
            let rest = line.trim().strip_prefix("FILE ")?.trim();
            let name = match rest.strip_prefix('"') {
                Some(quoted) => quoted.split('"').next()?,
                None => rest.split_whitespace().next()?,
            };
            Some(path.parent()?.join(name))
        })
    });
    first_track.unwrap_or_else(|| path.to_path_buf())
}

struct Hashes {
    crc32: String,
    sha1: String,
    headerless_sha1: Option<String>,
}

/// The CRC-32 ScreenScraper and DATs know a ROM by, as 8 lowercase hex
/// digits: the first track of a cue sheet. Kept in `file_hashes`.
pub async fn rom_crc32(pool: &SqlitePool, path: &Path) -> CommandResult<String> {
    let format = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let file = hash_target(path, &format);
    Ok(cached_or_fresh_hashes(pool, &file)
        .await?
        .crc32
        .to_ascii_lowercase())
}

async fn cached_or_fresh_hashes(pool: &SqlitePool, path: &Path) -> CommandResult<Hashes> {
    let metadata = tokio::fs::metadata(path).await?;
    let size = i64::try_from(metadata.len()).unwrap_or(i64::MAX);
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| i64::try_from(duration.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    let key = path.display().to_string();
    let cached = sqlx::query!(
        "SELECT crc32, sha1, headerless_sha1 FROM file_hashes WHERE path = ? AND size = ? AND modified_at = ?",
        key,
        size,
        modified
    )
    .fetch_optional(pool)
    .await?;
    if let Some(cached) = cached {
        return Ok(Hashes {
            crc32: cached.crc32,
            sha1: cached.sha1,
            headerless_sha1: cached.headerless_sha1,
        });
    }

    let owned = path.to_path_buf();
    let (full, headerless) = tokio::task::spawn_blocking(move || {
        let full = hashing::hash_file(&owned)?;
        let headerless = hashing::hash_without_nes_header(&owned)?;
        Ok::<_, std::io::Error>((full, headerless))
    })
    .await??;
    let headerless_sha1 = headerless.map(|hashes| hashes.sha1);
    let now = now_seconds();
    sqlx::query!(
        "INSERT INTO file_hashes (path, size, modified_at, crc32, sha1, headerless_sha1, hashed_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (path) DO UPDATE SET size = excluded.size, modified_at = excluded.modified_at,
             crc32 = excluded.crc32, sha1 = excluded.sha1, headerless_sha1 = excluded.headerless_sha1,
             hashed_at = excluded.hashed_at",
        key,
        size,
        modified,
        full.crc32,
        full.sha1,
        headerless_sha1,
        now
    )
    .execute(pool)
    .await?;
    Ok(Hashes {
        crc32: full.crc32,
        sha1: full.sha1,
        headerless_sha1,
    })
}

/// Only an exact hash match counts: a serial names the game but does not
/// prove the dump is good, so it never earns the Verified badge.
async fn match_dat(pool: &SqlitePool, hashes: &Hashes) -> CommandResult<Option<String>> {
    for sha1 in std::iter::once(&hashes.sha1).chain(hashes.headerless_sha1.as_ref()) {
        let found =
            sqlx::query_scalar!("SELECT game FROM dat_entries WHERE sha1 = ? LIMIT 1", sha1)
                .fetch_optional(pool)
                .await?;
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use patina_core::game::Store;
    use patina_core::platform::Platform;
    use patina_importers::{Artwork, ImportedGame, LaunchTarget};

    use super::*;
    use crate::db::test_pool;
    use crate::library::merge_scan;

    /// A hash no test file has.
    const UNKNOWN_SHA1: &str = "0000000000000000000000000000000000000000";

    fn dat_text(sha1: &str) -> String {
        format!(
            r#"<?xml version="1.0"?>
<datafile>
  <header><name>Nintendo - Game Boy</name></header>
  <game name="Patina Test (World)">
    <rom name="Patina Test (World).gb" size="15" crc="00000000" sha1="{sha1}"/>
  </game>
</datafile>"#
        )
    }

    fn rom_game(path: &Path) -> ImportedGame {
        ImportedGame {
            store: Store::Manual,
            external_id: "rom:Patina Test.gb".to_owned(),
            title: "Patina Test".to_owned(),
            platform: Platform::Gb,
            is_installed: true,
            install_path: Some(path.parent().expect("has a parent").to_path_buf()),
            size_bytes: Some(15),
            playtime_minutes: 0,
            last_played: None,
            launch: Some(LaunchTarget::Rom {
                path: path.to_path_buf(),
            }),
            artwork: Artwork::default(),
            metadata: Default::default(),
            version: None,
            file_format: Some("gb".to_owned()),
            serial: None,
        }
    }

    async fn verified_name(pool: &SqlitePool) -> Option<String> {
        sqlx::query_scalar!("SELECT verified_name FROM game_sources")
            .fetch_one(pool)
            .await
            .expect("one source")
    }

    async fn setup(dat_sha1: &str) -> (SqlitePool, tempfile::TempDir) {
        let pool = test_pool().await;
        let folder = tempfile::tempdir().expect("temporary folder");
        let rom = folder.path().join("Patina Test.gb");
        std::fs::write(&rom, b"patina test rom").expect("write rom");
        let dat = folder.path().join("gb.dat");
        std::fs::File::create(&dat)
            .and_then(|mut file| file.write_all(dat_text(dat_sha1).as_bytes()))
            .expect("write dat");
        merge_scan(
            &pool,
            Store::Manual,
            crate::library::Scope::Folder(folder.path()),
            &[rom_game(&rom)],
        )
        .await
        .expect("merge");
        import_dat(&pool, dat).await.expect("import dat");
        (pool, folder)
    }

    #[tokio::test]
    async fn verifies_a_rom_whose_hash_is_in_a_dat() {
        let (pool, folder) = setup(&sha1_of(b"patina test rom")).await;
        assert_eq!(identify_pending(&pool).await.expect("identify"), 1);
        assert_eq!(
            verified_name(&pool).await.as_deref(),
            Some("Patina Test (World)")
        );
        drop(folder);
    }

    #[tokio::test]
    async fn hashes_once_until_the_file_changes() {
        let (pool, folder) = setup(UNKNOWN_SHA1).await;
        identify_pending(&pool).await.expect("identify");
        let rom = folder.path().join("Patina Test.gb");
        let first = cached_or_fresh_hashes(&pool, &rom).await.expect("cached");
        assert_eq!(first.sha1, sha1_of(b"patina test rom"));
        std::fs::write(&rom, b"patina test rom, patched").expect("rewrite");
        let second = cached_or_fresh_hashes(&pool, &rom).await.expect("fresh");
        assert_eq!(second.sha1, sha1_of(b"patina test rom, patched"));
    }

    #[tokio::test]
    async fn leaves_an_unknown_dump_unverified() {
        let (pool, _folder) = setup(UNKNOWN_SHA1).await;
        assert_eq!(identify_pending(&pool).await.expect("identify"), 0);
        assert_eq!(verified_name(&pool).await, None);
    }

    #[tokio::test]
    async fn reimporting_a_dat_replaces_it() {
        let (pool, folder) = setup(UNKNOWN_SHA1).await;
        let dat = folder.path().join("gb.dat");
        std::fs::write(&dat, dat_text(&sha1_of(b"patina test rom"))).expect("rewrite dat");
        let dats = import_dat(&pool, dat).await.expect("import again");
        assert_eq!(dats.len(), 1);
        assert_eq!(identify_pending(&pool).await.expect("identify"), 1);
    }

    #[tokio::test]
    async fn refuses_a_file_that_is_not_a_dat() {
        let pool = test_pool().await;
        let folder = tempfile::tempdir().expect("temporary folder");
        let text = folder.path().join("notes.dat");
        std::fs::write(&text, b"not xml at all").expect("write");
        let error = import_dat(&pool, text).await.expect_err("not a dat");
        assert_eq!(error.code, ErrorCode::WrongFile);
    }

    fn sha1_of(bytes: &[u8]) -> String {
        let folder = tempfile::tempdir().expect("temporary folder");
        let path = folder.path().join("bytes");
        std::fs::write(&path, bytes).expect("write");
        hashing::hash_file(&path).expect("hash").sha1
    }
}
