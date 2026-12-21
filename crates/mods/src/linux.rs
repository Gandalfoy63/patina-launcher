//! The overlay on Linux: the game runs in its own user and mount
//! namespace, where the game folder is an overlay of the enabled mods over
//! the real folder. No root and nothing installed; the real folder and the
//! rest of the system never see it.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;

use rustix::fs::{Mode, OFlags};
use rustix::mount::{MountFlags, MountPropagationFlags};
use rustix::thread::UnshareFlags;

use crate::plan::Plan;
use crate::{ModError, Result, io_error};

/// Everything [`enter`] needs, built ahead: between `fork` and `exec`
/// nothing may allocate.
pub struct Prepared {
    uid_map: Vec<u8>,
    gid_map: Vec<u8>,
    layers_root: CString,
    target: CString,
    options: CString,
    working_dir: CString,
}

fn c_string(bytes: &[u8]) -> Result<CString> {
    CString::new(bytes).map_err(|_| ModError::InvalidPlan("a path holds a NUL byte".to_owned()))
}

/// Checks the plan and builds what [`enter`] needs.
pub fn prepare(plan: &Plan) -> Result<Prepared> {
    plan.check()?;
    for folder in [&plan.upper, &plan.work] {
        std::fs::create_dir_all(folder).map_err(io_error(folder))?;
    }
    let working_dir = std::env::current_dir().map_err(io_error("."))?;
    let uid = rustix::process::getuid().as_raw();
    let gid = rustix::process::getgid().as_raw();
    Ok(Prepared {
        uid_map: format!("{uid} {uid} 1").into_bytes(),
        gid_map: format!("{gid} {gid} 1").into_bytes(),
        layers_root: c_string(plan.layers_root.as_os_str().as_bytes())?,
        target: c_string(plan.target.as_os_str().as_bytes())?,
        options: c_string(plan.mount_options().as_bytes())?,
        working_dir: c_string(working_dir.as_os_str().as_bytes())?,
    })
}

fn write_proc(path: &std::ffi::CStr, contents: &[u8]) -> std::io::Result<()> {
    let file = rustix::fs::open(path, OFlags::WRONLY | OFlags::CLOEXEC, Mode::empty())?;
    rustix::io::write(&file, contents)?;
    Ok(())
}

/// Moves this process into a new user and mount namespace and mounts the
/// overlay on the game folder. The process must be single-threaded: call it
/// first thing in a wrapper, or between `fork` and `exec`. It allocates nothing.
pub fn enter(prepared: &Prepared) -> std::io::Result<()> {
    // SAFETY: called while the process has one thread (see above), so no
    // other thread can observe the change of namespaces.
    unsafe { rustix::thread::unshare_unsafe(UnshareFlags::NEWUSER | UnshareFlags::NEWNS)? };
    // Keep our own user and group ids inside the namespace. `setgroups`
    // must be denied before an unprivileged process may write `gid_map`.
    write_proc(c"/proc/self/setgroups", b"deny")?;
    write_proc(c"/proc/self/uid_map", &prepared.uid_map)?;
    write_proc(c"/proc/self/gid_map", &prepared.gid_map)?;
    // Nothing mounted here reaches the rest of the system.
    rustix::mount::mount_change(
        c"/",
        MountPropagationFlags::REC | MountPropagationFlags::PRIVATE,
    )?;
    rustix::process::chdir(prepared.layers_root.as_c_str())?;
    rustix::mount::mount(
        c"overlay",
        prepared.target.as_c_str(),
        c"overlay",
        MountFlags::empty(),
        Some(prepared.options.as_c_str()),
    )?;
    rustix::process::chdir(prepared.working_dir.as_c_str())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::CommandExt;
    use std::path::Path;

    use super::*;

    /// Some kernels and containers forbid unprivileged user namespaces;
    /// the overlay cannot work there, and this test says so.
    fn namespaces_allowed() -> bool {
        std::process::Command::new("unshare")
            .args(["--user", "--mount", "true"])
            .status()
            .is_ok_and(|status| status.success())
    }

    #[test]
    fn the_game_sees_its_mods_and_its_folder_stays_untouched() {
        if !namespaces_allowed() {
            eprintln!("unprivileged user namespaces are off here: overlay not tested");
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let game = root.join("game");
        let mods = root.join("mods");
        for folder in [&game, &mods.join("1"), &mods.join("2")] {
            std::fs::create_dir_all(folder).unwrap();
        }
        std::fs::write(game.join("a.txt"), "base").unwrap();
        std::fs::write(mods.join("1/a.txt"), "first").unwrap();
        std::fs::write(mods.join("2/a.txt"), "second").unwrap();
        std::fs::write(mods.join("1/b.txt"), "extra").unwrap();
        let plan = Plan::new(
            game.clone(),
            mods,
            &["1".to_owned(), "2".to_owned()],
            root.join("upper"),
            root.join("work"),
        );
        let prepared = prepare(&plan).unwrap();
        let script = format!(
            "cat '{0}/a.txt' '{0}/b.txt' && echo saved > '{0}/save.txt'",
            game.display()
        );
        let mut command = std::process::Command::new("sh");
        command.args(["-c", &script]);
        // SAFETY: `enter` allocates nothing and only makes system calls,
        // which is what may run between fork and exec.
        unsafe { command.pre_exec(move || enter(&prepared)) };
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&output.stdout), "secondextra");

        assert_eq!(std::fs::read_to_string(game.join("a.txt")).unwrap(), "base");
        assert!(!game.join("b.txt").exists());
        assert!(
            !game.join("save.txt").exists(),
            "the game's writes stay out of its folder"
        );
        assert!(Path::new(&root.join("upper/save.txt")).exists());
    }
}
