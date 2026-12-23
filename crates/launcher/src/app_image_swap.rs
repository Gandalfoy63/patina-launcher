//! Replacing the AppImage Patina runs from. The path of the AppImage names a
//! complete, runnable file at every moment: the new version is written beside
//! it, flushed and tried, the old one is kept, and one rename swaps them.
//!
//! Everything here blocks: call it from `spawn_blocking`.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

/// Beside the AppImage, so a rename never crosses file systems. A folder of
/// its own: tools that watch for AppImages would list the copies.
const WORK_FOLDER: &str = ".patina-update";
const STAGED_FILE: &str = "new.AppImage";
const BACKUP_FILE: &str = "previous.AppImage";
/// Made and removed to learn whether the folder can be changed.
const PROBE_FOLDER: &str = ".patina-update-probe";

const ELF_MAGIC: &[u8] = b"\x7fELF";
/// "AI" and the format's version, where an ELF header has room for it.
const APPIMAGE_MAGIC: &[u8] = b"AI\x02";
const APPIMAGE_MAGIC_OFFSET: usize = 8;
const ELF_HEADER_BYTES: usize = 64;
const SQUASHFS_MAGIC: &[u8] = b"hsqs";
const SQUASHFS_HEADER_BYTES: usize = 48;
const SQUASHFS_SIZE_OFFSET: usize = 40;

const WRITE_CHUNK_BYTES: usize = 1024 * 1024;
/// Left free on the disk after an update.
const SPARE_BYTES: u64 = 64 * 1024 * 1024;

const SELF_CHECK_LIMIT: Duration = Duration::from_secs(20);
const SELF_CHECK_POLL: Duration = Duration::from_millis(50);
/// Another thread starting a program can hold the new file open for writing
/// for a moment, and Linux then refuses to run it.
const BUSY_RETRIES: u32 = 10;
const BUSY_WAIT: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallState {
    Good,
    Missing,
    /// Something else, or only a part of it, is at the path.
    Damaged,
    /// The file is fine, but its folder cannot be changed.
    NotWritable,
}

/// Where the AppImage really is: a rename onto a link would replace the link.
pub fn resolve(target: &Path) -> PathBuf {
    target
        .canonicalize()
        .unwrap_or_else(|_| target.to_path_buf())
}

fn work_folder(target: &Path) -> io::Result<PathBuf> {
    Ok(folder_of(target)?.join(WORK_FOLDER))
}

fn folder_of(target: &Path) -> io::Result<&Path> {
    target
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the AppImage has no folder"))
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Fails unless `path` is a whole AppImage.
pub fn check_file(path: &Path) -> io::Result<()> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    let mut header = [0u8; ELF_HEADER_BYTES];
    file.read_exact(&mut header)
        .map_err(|_| invalid("too short for an AppImage"))?;
    let magic = &header[APPIMAGE_MAGIC_OFFSET..APPIMAGE_MAGIC_OFFSET + APPIMAGE_MAGIC.len()];
    if !header.starts_with(ELF_MAGIC) || magic != APPIMAGE_MAGIC {
        return Err(invalid("not an AppImage"));
    }
    let start = start_program_bytes(&header);
    if start >= length {
        return Err(invalid("the AppImage is cut off"));
    }
    file.seek(SeekFrom::Start(start))?;
    let mut content = [0u8; SQUASHFS_HEADER_BYTES];
    file.read_exact(&mut content)
        .map_err(|_| invalid("the AppImage is cut off"))?;
    // Another file system inside is allowed, its size is just not known.
    if content.starts_with(SQUASHFS_MAGIC) {
        let size = u64::from_le_bytes(
            content[SQUASHFS_SIZE_OFFSET..SQUASHFS_SIZE_OFFSET + 8]
                .try_into()
                .expect("the slice holds eight bytes"),
        );
        if start.saturating_add(size) > length {
            return Err(invalid("the AppImage is cut off"));
        }
    }
    Ok(())
}

/// An AppImage is a small 64-bit program, then its files. The program ends
/// with its section table.
fn start_program_bytes(header: &[u8; ELF_HEADER_BYTES]) -> u64 {
    let table = u64::from_le_bytes(header[40..48].try_into().expect("eight bytes"));
    let entry = u16::from_le_bytes(header[58..60].try_into().expect("two bytes"));
    let count = u16::from_le_bytes(header[60..62].try_into().expect("two bytes"));
    table.saturating_add(u64::from(entry) * u64::from(count))
}

/// Whether the AppImage at `target` is there, whole, and can be replaced.
pub fn inspect(target: &Path) -> io::Result<InstallState> {
    match check_file(target) {
        Ok(()) => {}
        Err(error) => {
            return match error.kind() {
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => Ok(InstallState::Missing),
                io::ErrorKind::InvalidData | io::ErrorKind::IsADirectory => {
                    Ok(InstallState::Damaged)
                }
                _ => Err(error),
            };
        }
    }
    Ok(if can_change_folder(target)? {
        InstallState::Good
    } else {
        InstallState::NotWritable
    })
}

/// Whether files can be renamed in the AppImage's folder.
pub fn can_change_folder(target: &Path) -> io::Result<bool> {
    let probe = folder_of(target)?.join(PROBE_FOLDER);
    match std::fs::create_dir(&probe) {
        Ok(()) => {}
        // Left by a Patina that was killed just then.
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
            ) =>
        {
            return Ok(false);
        }
        Err(error) => return Err(error),
    }
    std::fs::remove_dir(&probe)?;
    Ok(true)
}

/// The bytes that must be free on the AppImage's disk for a new version of
/// `size` bytes. A disk without hard links needs a second copy for the backup.
pub fn room_needed(size: u64, current_size: u64, can_link: bool) -> u64 {
    let backup = if can_link { 0 } else { current_size };
    size.saturating_add(backup).saturating_add(SPARE_BYTES)
}

/// Whether the disk holding `target` can give one file two names.
pub fn can_link(target: &Path) -> io::Result<bool> {
    let folder = make_work_folder(target)?;
    let probe = folder.join("link-probe");
    remove_if_there(&probe)?;
    let is_linked = std::fs::hard_link(target, &probe).is_ok();
    remove_if_there(&probe)?;
    Ok(is_linked)
}

fn make_work_folder(target: &Path) -> io::Result<PathBuf> {
    let folder = work_folder(target)?;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)?;
    Ok(folder)
}

fn remove_if_there(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// A rename or a new file survives a power cut once its folder is flushed.
fn flush_folder(folder: &Path) -> io::Result<()> {
    File::open(folder)?.sync_all()
}

/// Writes the new version beside the old one and flushes it to the disk.
pub fn stage(target: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let folder = make_work_folder(target)?;
    let staged = folder.join(STAGED_FILE);
    remove_if_there(&staged)?;
    let mode = std::fs::metadata(target).map_or(0, |current| current.permissions().mode());
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staged)?;
    for chunk in bytes.chunks(WRITE_CHUNK_BYTES) {
        file.write_all(chunk)?;
    }
    file.set_permissions(std::fs::Permissions::from_mode(mode & 0o7777 | 0o755))?;
    file.sync_all()?;
    drop(file);
    flush_folder(&folder)?;
    if std::fs::metadata(&staged)?.len() != bytes.len() as u64 {
        return Err(invalid("the new version was not written whole"));
    }
    check_file(&staged)?;
    Ok(staged)
}

/// Keeps the current version under a second name, whole at every moment.
fn keep_backup(target: &Path) -> io::Result<PathBuf> {
    let folder = make_work_folder(target)?;
    let backup = folder.join(BACKUP_FILE);
    let partial = folder.join("previous.part");
    remove_if_there(&partial)?;
    if std::fs::hard_link(target, &partial).is_err() {
        std::fs::copy(target, &partial)?;
        File::open(&partial)?.sync_all()?;
    }
    std::fs::rename(&partial, &backup)?;
    // Two names of one file: Linux then leaves both, and the rename does nothing.
    remove_if_there(&partial)?;
    flush_folder(&folder)?;
    Ok(backup)
}

/// The moments a crash can fall between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    BackedUp,
    Recorded,
    Swapped,
    Flushed,
}

/// Puts the staged version in place. `record` notes on the disk what is about
/// to happen, with the backup to go back to; it runs just before the swap.
/// `after` runs between the steps.
pub fn commit(
    target: &Path,
    staged: &Path,
    keeps_backup: bool,
    record: impl FnOnce(Option<&Path>) -> io::Result<()>,
    mut after: impl FnMut(Step),
) -> io::Result<()> {
    let backup = if keeps_backup {
        Some(keep_backup(target)?)
    } else {
        None
    };
    after(Step::BackedUp);
    record(backup.as_deref())?;
    after(Step::Recorded);
    std::fs::rename(staged, target)?;
    after(Step::Swapped);
    flush_folder(folder_of(target)?)?;
    after(Step::Flushed);
    Ok(())
}

/// Whether a staged version was moved into place.
pub fn is_swapped(target: &Path) -> io::Result<bool> {
    Ok(!work_folder(target)?.join(STAGED_FILE).try_exists()?)
}

/// Puts the previous version back in one rename.
pub fn roll_back(target: &Path, backup: &Path) -> io::Result<()> {
    check_file(backup)?;
    match std::fs::rename(backup, target) {
        // The AppImage was moved to another disk after the update. The backup
        // stays where it is until the update is over.
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            let near = make_work_folder(target)?.join(STAGED_FILE);
            remove_if_there(&near)?;
            std::fs::copy(backup, &near)?;
            File::open(&near)?.sync_all()?;
            check_file(&near)?;
            std::fs::rename(&near, target)?;
        }
        renamed => renamed?,
    }
    flush_folder(folder_of(target)?)
}

/// The new version while it is not in place yet, which nothing needs once an
/// update failed.
pub fn staged_file(target: &Path) -> Option<PathBuf> {
    Some(work_folder(target).ok()?.join(STAGED_FILE))
}

/// The folders an update of `target` used: beside it, and beside the place it
/// was in when `backup` was made.
pub fn work_folders(target: &Path, backup: Option<&Path>) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = work_folder(target).into_iter().collect();
    let earlier = backup
        .and_then(Path::parent)
        .filter(|folder| is_work_folder(folder));
    if let Some(earlier) = earlier
        && !folders.iter().any(|folder| folder == earlier)
    {
        folders.push(earlier.to_path_buf());
    }
    folders
}

pub fn is_work_folder(folder: &Path) -> bool {
    folder.file_name().is_some_and(|name| name == WORK_FOLDER)
}

/// Removes what an update left beside the AppImage. Never the AppImage.
pub fn clean(target: &Path) -> io::Result<()> {
    remove_work_folder(&work_folder(target)?)
}

pub fn remove_work_folder(folder: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Runs the staged version once, so one that cannot start on this PC never
/// replaces the one that does. This covers the AppImage's start program, its
/// scripts and every library; the window is tried after the swap.
pub fn self_check(staged: &Path, version: &str) -> io::Result<()> {
    // A file, not a pipe: what the AppImage leaves running for a moment to
    // close itself would keep a pipe open.
    let answer = staged.with_extension("answer");
    let mut command = crate::host::command(staged);
    command
        .arg(crate::SELF_CHECK_FLAG)
        .stdin(Stdio::null())
        .stdout(File::create(&answer)?)
        .stderr(Stdio::null());
    crate::relaunch::skip_launcher(&mut command);
    let mut child = start_when_free(&mut command)?;
    let deadline = Instant::now() + SELF_CHECK_LIMIT;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            child.kill()?;
            child.wait()?;
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the new version did not answer in time",
            ));
        }
        std::thread::sleep(SELF_CHECK_POLL);
    };
    if !status.success() {
        return Err(io::Error::other(format!(
            "the new version stopped with {status}"
        )));
    }
    let said = String::from_utf8_lossy(&std::fs::read(&answer)?).into_owned();
    remove_if_there(&answer)?;
    if !said.lines().any(|line| line.trim() == version) {
        return Err(io::Error::other("the new version gave another version"));
    }
    Ok(())
}

fn start_when_free(command: &mut std::process::Command) -> io::Result<std::process::Child> {
    let mut retries = 0;
    loop {
        match command.spawn() {
            Err(error)
                if error.kind() == io::ErrorKind::ExecutableFileBusy && retries < BUSY_RETRIES =>
            {
                retries += 1;
                std::thread::sleep(BUSY_WAIT);
            }
            other => return other,
        }
    }
}

/// Whether this process is the AppImage that `appimage` names, and not a
/// program some other AppImage started, which inherits its variables.
pub fn is_own(
    executable: &Path,
    folder: Option<&Path>,
    appimage: Option<&Path>,
    is_built_as_appimage: bool,
) -> bool {
    is_built_as_appimage
        && folder.is_some_and(|folder| {
            !folder.as_os_str().is_empty() && executable.starts_with(resolve(folder))
        })
        && appimage.is_some_and(Path::is_absolute)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A file with an AppImage's structure: header, section table, squashfs.
    pub(crate) fn fake_app_image(fill: u8, content_bytes: usize) -> Vec<u8> {
        let mut bytes = vec![0u8; ELF_HEADER_BYTES];
        bytes[..4].copy_from_slice(ELF_MAGIC);
        bytes[APPIMAGE_MAGIC_OFFSET..APPIMAGE_MAGIC_OFFSET + 3].copy_from_slice(APPIMAGE_MAGIC);
        bytes[40..48].copy_from_slice(&(ELF_HEADER_BYTES as u64).to_le_bytes());
        bytes[58..60].copy_from_slice(&64u16.to_le_bytes());
        bytes[60..62].copy_from_slice(&1u16.to_le_bytes());
        bytes.resize(ELF_HEADER_BYTES + 64, 0);
        let mut content = vec![fill; content_bytes.max(SQUASHFS_HEADER_BYTES)];
        content[..4].copy_from_slice(SQUASHFS_MAGIC);
        let size = content.len() as u64;
        content[SQUASHFS_SIZE_OFFSET..SQUASHFS_SIZE_OFFSET + 8]
            .copy_from_slice(&size.to_le_bytes());
        bytes.extend(content);
        bytes
    }

    fn installed(content: &[u8]) -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let target = folder.path().join("Patina.AppImage");
        std::fs::write(&target, content).unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
        (folder, target)
    }

    #[test]
    fn tells_a_whole_app_image_from_a_part_of_one() {
        let whole = fake_app_image(1, 5000);
        let (_folder, target) = installed(&whole);
        assert!(check_file(&target).is_ok());
        assert_eq!(inspect(&target).unwrap(), InstallState::Good);

        for length in [0, 10, 64, 100, 150, whole.len() - 1] {
            std::fs::write(&target, &whole[..length]).unwrap();
            assert_eq!(inspect(&target).unwrap(), InstallState::Damaged, "{length}");
        }
        std::fs::write(
            &target,
            "#!/bin/sh\necho not an AppImage at all, only a long script\n",
        )
        .unwrap();
        assert_eq!(inspect(&target).unwrap(), InstallState::Damaged);
        std::fs::remove_file(&target).unwrap();
        assert_eq!(inspect(&target).unwrap(), InstallState::Missing);
    }

    #[test]
    fn a_folder_that_cannot_change_is_not_writable() {
        let (folder, target) = installed(&fake_app_image(1, 5000));
        let set = |mode| {
            std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(mode)).unwrap();
        };
        set(0o555);
        // Root may write anywhere.
        let expected = if std::fs::create_dir(folder.path().join("root")).is_ok() {
            InstallState::Good
        } else {
            InstallState::NotWritable
        };
        let found = inspect(&target).unwrap();
        let staged = stage(&target, &fake_app_image(2, 5000));
        set(0o755);
        assert_eq!(found, expected);
        if expected == InstallState::NotWritable {
            assert_eq!(staged.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        }
        assert_eq!(std::fs::read(&target).unwrap(), fake_app_image(1, 5000));
    }

    #[test]
    fn swaps_and_goes_back() {
        let (old, new) = (fake_app_image(1, 5000), fake_app_image(2, 9000));
        let (folder, target) = installed(&old);
        let staged = stage(&target, &new).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), old);
        assert!(!is_swapped(&target).unwrap());
        assert_ne!(
            std::fs::metadata(&staged).unwrap().permissions().mode() & 0o111,
            0
        );

        let mut kept = None;
        commit(
            &target,
            &staged,
            true,
            |backup| {
                kept = backup.map(Path::to_path_buf);
                Ok(())
            },
            |_| assert!(check_file(&target).is_ok()),
        )
        .unwrap();
        let kept = kept.unwrap();
        assert!(is_swapped(&target).unwrap());
        assert_eq!(std::fs::read(&target).unwrap(), new);
        assert_eq!(std::fs::read(&kept).unwrap(), old);

        roll_back(&target, &kept).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), old);
        clean(&target).unwrap();
        let names: Vec<_> = std::fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["Patina.AppImage"]);
    }

    #[test]
    fn goes_back_across_disks() {
        let (old, new) = (fake_app_image(1, 5000), fake_app_image(2, 9000));
        let (_folder, target) = installed(&new);
        // The build folder is usually on another disk than the temporary one.
        let builds = std::env::current_exe().unwrap();
        let elsewhere = tempfile::tempdir_in(builds.parent().unwrap()).unwrap();
        let backup = elsewhere.path().join("previous.AppImage");
        std::fs::write(&backup, &old).unwrap();
        roll_back(&target, &backup).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), old);
    }

    #[test]
    fn a_damaged_backup_never_replaces_a_working_file() {
        let new = fake_app_image(2, 9000);
        let (folder, target) = installed(&new);
        let backup = folder.path().join("backup");
        std::fs::write(&backup, &fake_app_image(1, 5000)[..3000]).unwrap();
        assert!(roll_back(&target, &backup).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), new);
    }

    #[test]
    fn a_new_file_that_is_not_whole_is_refused() {
        let old = fake_app_image(1, 5000);
        let (_folder, target) = installed(&old);
        assert!(stage(&target, &fake_app_image(2, 9000)[..4000]).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), old);
    }

    #[test]
    fn a_failed_record_changes_nothing() {
        let old = fake_app_image(1, 5000);
        let (_folder, target) = installed(&old);
        let staged = stage(&target, &fake_app_image(2, 9000)).unwrap();
        let result = commit(
            &target,
            &staged,
            true,
            |_| Err(io::Error::from(io::ErrorKind::StorageFull)),
            |_| {},
        );
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::StorageFull);
        assert_eq!(std::fs::read(&target).unwrap(), old);
    }

    #[test]
    fn a_link_to_the_app_image_stays_a_link() {
        let (folder, target) = installed(&fake_app_image(1, 5000));
        let link = folder.path().join("link.AppImage");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_eq!(resolve(&link), resolve(&target));
    }

    #[test]
    fn counts_the_room_a_backup_takes() {
        assert_eq!(room_needed(100, 90, true), 100 + SPARE_BYTES);
        assert_eq!(room_needed(100, 90, false), 190 + SPARE_BYTES);
        let (_folder, target) = installed(&fake_app_image(1, 5000));
        assert!(can_link(&target).unwrap());
    }

    #[test]
    fn only_its_own_app_image_is_replaced() {
        let (executable, folder) = (
            Path::new("/tmp/.mount_PatinaX/usr/bin/patina"),
            Path::new("/tmp/.mount_PatinaX"),
        );
        let appimage = Path::new("/home/player/Patina.AppImage");
        assert!(is_own(executable, Some(folder), Some(appimage), true));
        // Installed from a package.
        assert!(!is_own(executable, Some(folder), Some(appimage), false));
        // Started by another AppImage.
        assert!(!is_own(
            Path::new("/usr/bin/patina"),
            Some(folder),
            Some(appimage),
            true
        ));
        assert!(!is_own(executable, None, Some(appimage), true));
        assert!(!is_own(executable, Some(folder), None, true));
        assert!(!is_own(
            executable,
            Some(folder),
            Some(Path::new("Patina.AppImage")),
            true
        ));
    }

    const KILL_AT: &str = "PATINA_TEST_KILL_AT";
    const KILL_FOLDER: &str = "PATINA_TEST_KILL_FOLDER";
    const LARGE_CONTENT: usize = 24 * 1024 * 1024;

    /// Not a test by itself: the process `a_kill_leaves_a_whole_file` starts
    /// and that dies in the middle of an update.
    #[test]
    fn killed_worker() {
        let (Some(folder), Ok(moment)) = (std::env::var_os(KILL_FOLDER), std::env::var(KILL_AT))
        else {
            return;
        };
        let die_at = |step: &str| {
            if moment == step {
                rustix::process::kill_process(
                    rustix::process::getpid(),
                    rustix::process::Signal::KILL,
                )
                .unwrap();
            }
        };
        let target = PathBuf::from(folder).join("Patina.AppImage");
        let staged = stage(&target, &fake_app_image(2, LARGE_CONTENT)).unwrap();
        die_at("Staged");
        commit(
            &target,
            &staged,
            true,
            |_| Ok(()),
            |step| die_at(&format!("{step:?}")),
        )
        .unwrap();
    }

    fn start_worker(folder: &Path, moment: &str) -> std::process::Child {
        std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "app_image_swap::tests::killed_worker"])
            .env(KILL_FOLDER, folder)
            .env(KILL_AT, moment)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    #[test]
    fn a_kill_leaves_a_whole_file() {
        let (old, new) = (fake_app_image(1, 5000), fake_app_image(2, LARGE_CONTENT));
        let check = |target: &Path, expected: Option<&[u8]>| {
            check_file(target).unwrap();
            let mode = std::fs::metadata(target).unwrap().permissions().mode();
            assert_eq!(mode & 0o111, 0o111);
            let found = std::fs::read(target).unwrap();
            match expected {
                Some(expected) => assert!(found == expected),
                None => assert!(found == old || found == new),
            }
            // Whatever is left, the next update works.
            let staged = stage(target, &new).unwrap();
            commit(target, &staged, true, |_| Ok(()), |_| {}).unwrap();
            assert!(std::fs::read(target).unwrap() == new);
        };
        for (moment, expected) in [
            ("Staged", &old),
            ("BackedUp", &old),
            ("Recorded", &old),
            ("Swapped", &new),
            ("Flushed", &new),
        ] {
            let (folder, target) = installed(&old);
            let status = start_worker(folder.path(), moment).wait().unwrap();
            assert!(!status.success(), "{moment}: the worker must have died");
            check(&target, Some(expected));
        }
        // And at any other time, such as halfway through a write.
        for delay in (0..60).step_by(3) {
            let (folder, target) = installed(&old);
            let mut worker = start_worker(folder.path(), "never");
            std::thread::sleep(Duration::from_millis(delay));
            worker.kill().unwrap();
            worker.wait().unwrap();
            check(&target, None);
        }
    }

    fn script(folder: &Path, content: &str) -> PathBuf {
        let path = folder.join("new.AppImage");
        std::fs::write(&path, format!("#!/bin/sh\n{content}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn a_new_version_must_say_who_it_is() {
        let folder = tempfile::tempdir().unwrap();
        let answers = script(
            folder.path(),
            r#"[ "$1" = --self-check ] && echo note && echo 9.8.7"#,
        );
        assert!(self_check(&answers, "9.8.7").is_ok());
        assert!(self_check(&answers, "9.8.8").is_err());
        assert!(self_check(&script(folder.path(), "exit 127"), "9.8.7").is_err());
        assert!(self_check(&script(folder.path(), "kill -SEGV $$"), "9.8.7").is_err());
        assert!(self_check(&folder.path().join("absent"), "9.8.7").is_err());
    }
}
