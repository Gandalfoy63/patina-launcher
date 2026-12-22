//! Windows: usvfs, Mod Organizer 2's user-space virtual file system
//! (GPL-3.0-or-later), shows a game its mods without touching its folder.
//! `patina --with-mods` creates a virtual file system, links each enabled
//! mod over the game folder in load order and the profile's writes folder
//! last (new files go there), starts the game with usvfs's hooks inside,
//! and waits until every process in it has ended. usvfs ships next to
//! Patina in `usvfs/` (`usvfs_x64.dll`, with `usvfs_x86.dll` and the proxies
//! for 32-bit games); it is loaded at run time, so Patina runs without it.
//! Never used with anti-cheat games: the launcher leaves their mods off.

use std::ffi::{CStr, CString, OsStr, OsString, c_char, c_void};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, FALSE, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, INFINITE, PROCESS_INFORMATION, STARTUPINFOW, WaitForSingleObject,
};
use windows_sys::core::BOOL;

use crate::plan::Plan;
use crate::{ModError, Result, command_line, io_error};

pub const DLL_NAME: &str = "usvfs_x64.dll";
/// From usvfs.h: file creation in the target goes to this source.
const LINKFLAG_CREATETARGET: u32 = 0x0000_0004;
/// From usvfs.h: link folders inside folders too.
const LINKFLAG_RECURSIVE: u32 = 0x0000_0008;
/// More processes than any game and its helpers start.
const MAX_PROCESSES: usize = 1024;
const PROCESS_POLL: Duration = Duration::from_secs(1);

/// Whether usvfs ships in `usvfs_dir`.
pub fn is_supported(usvfs_dir: &Path) -> bool {
    usvfs_dir.join(DLL_NAME).is_file()
}

// Signatures from usvfs.h and usvfsparameters.h (v0.5.7). On x86-64,
// `WINAPI` and the C convention are the same.
type CreateParameters = unsafe extern "C" fn() -> *mut c_void;
type SetInstanceName = unsafe extern "C" fn(*mut c_void, *const c_char);
type FreeParameters = unsafe extern "C" fn(*mut c_void);
type CreateVfs = unsafe extern "system" fn(*const c_void) -> BOOL;
type DisconnectVfs = unsafe extern "system" fn();
type LinkDirectory = unsafe extern "system" fn(*const u16, *const u16, u32) -> BOOL;
type CreateProcessHooked = unsafe extern "system" fn(
    *const u16,
    *mut u16,
    *const c_void,
    *const c_void,
    BOOL,
    u32,
    *const c_void,
    *const u16,
    *mut STARTUPINFOW,
    *mut PROCESS_INFORMATION,
) -> BOOL;
type ProcessList = unsafe extern "system" fn(*mut usize, *mut u32) -> BOOL;

struct Usvfs {
    create_parameters: CreateParameters,
    set_instance_name: SetInstanceName,
    free_parameters: FreeParameters,
    create_vfs: CreateVfs,
    disconnect_vfs: DisconnectVfs,
    link_directory: LinkDirectory,
    create_process_hooked: CreateProcessHooked,
    process_list: ProcessList,
}

fn mount_error(message: &str) -> ModError {
    ModError::Mount(std::io::Error::other(format!(
        "{message}: {}",
        std::io::Error::last_os_error()
    )))
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(std::iter::once(0)).collect()
}

/// Looks up an export of usvfs.
///
/// # Safety
/// `T` must be the function pointer type of the export `name`, as usvfs.h
/// declares it.
unsafe fn symbol<T: Copy>(module: HMODULE, name: &CStr) -> Result<T> {
    const { assert!(size_of::<T>() == size_of::<usize>()) };
    // SAFETY: `module` is a loaded library and `name` is NUL-terminated.
    let Some(address) = (unsafe { GetProcAddress(module, name.as_ptr().cast()) }) else {
        return Err(mount_error("usvfs is missing a function Patina needs"));
    };
    // SAFETY: the caller promises `T` is this export's real signature, and
    // both are function pointers of the same size.
    Ok(unsafe { std::mem::transmute_copy(&address) })
}

impl Usvfs {
    fn load(usvfs_dir: &Path) -> Result<Self> {
        let path = wide(usvfs_dir.join(DLL_NAME).as_os_str());
        // SAFETY: `path` is NUL-terminated. The altered search path makes
        // usvfs find its own files next to it. The library stays loaded for
        // the life of this process, so the pointers below stay valid.
        let module = unsafe {
            LoadLibraryExW(
                path.as_ptr(),
                std::ptr::null_mut(),
                LOAD_WITH_ALTERED_SEARCH_PATH,
            )
        };
        if module.is_null() {
            return Err(mount_error("could not load usvfs"));
        }
        // SAFETY: each type is the signature of that export in usvfs.h.
        unsafe {
            Ok(Self {
                create_parameters: symbol(module, c"usvfsCreateParameters")?,
                set_instance_name: symbol(module, c"usvfsSetInstanceName")?,
                free_parameters: symbol(module, c"usvfsFreeParameters")?,
                create_vfs: symbol(module, c"usvfsCreateVFS")?,
                disconnect_vfs: symbol(module, c"usvfsDisconnectVFS")?,
                link_directory: symbol(module, c"usvfsVirtualLinkDirectoryStatic")?,
                create_process_hooked: symbol(module, c"usvfsCreateProcessHooked")?,
                process_list: symbol(module, c"usvfsGetVFSProcessList")?,
            })
        }
    }

    fn create(&self, instance: &CStr) -> Result<Connection<'_>> {
        // SAFETY: the parameters are created, filled and freed here only;
        // usvfs copies what it keeps.
        unsafe {
            let parameters = (self.create_parameters)();
            if parameters.is_null() {
                return Err(mount_error("usvfs could not start"));
            }
            (self.set_instance_name)(parameters, instance.as_ptr());
            let is_created = (self.create_vfs)(parameters);
            (self.free_parameters)(parameters);
            if is_created == FALSE {
                return Err(mount_error("usvfs could not create the virtual folder"));
            }
        }
        Ok(Connection { usvfs: self })
    }

    fn link(&self, source: &Path, target: &Path, flags: u32) -> Result<()> {
        let source_wide = wide(source.as_os_str());
        let target_wide = wide(target.as_os_str());
        // SAFETY: both paths are NUL-terminated and outlive the call.
        let is_linked =
            unsafe { (self.link_directory)(source_wide.as_ptr(), target_wide.as_ptr(), flags) };
        if is_linked == FALSE {
            return Err(mount_error("usvfs could not show a mod to the game"));
        }
        Ok(())
    }

    /// Processes in the virtual file system other than this one.
    fn other_processes(&self) -> usize {
        let mut processes = vec![0u32; MAX_PROCESSES];
        let mut count = processes.len();
        // SAFETY: `count` holds the buffer's length; usvfs writes at most that many.
        let is_listed = unsafe { (self.process_list)(&mut count, processes.as_mut_ptr()) };
        if is_listed == FALSE {
            return 0;
        }
        let own = std::process::id();
        processes[..count.min(MAX_PROCESSES)]
            .iter()
            .filter(|process| **process != own)
            .count()
    }
}

/// Disconnects from the virtual file system when dropped.
struct Connection<'a> {
    usvfs: &'a Usvfs,
}

impl Drop for Connection<'_> {
    fn drop(&mut self) {
        // SAFETY: the virtual file system was created by `Usvfs::create`.
        unsafe { (self.usvfs.disconnect_vfs)() };
    }
}

/// Starts `program` hooked and waits for it, then for every process it left in the VFS.
fn start_and_wait(usvfs: &Usvfs, program: &OsStr, arguments: &[OsString]) -> Result<u32> {
    let application = wide(program);
    let arguments: Vec<Vec<u16>> = arguments
        .iter()
        .map(|argument| argument.encode_wide().collect())
        .collect();
    let mut line = command_line::join(&program.encode_wide().collect::<Vec<_>>(), &arguments);
    line.push(0);
    // SAFETY: both structures are plain data, valid when zeroed.
    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = u32::try_from(size_of::<STARTUPINFOW>()).unwrap_or(u32::MAX);
    // SAFETY: as above.
    let mut process: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: the strings are NUL-terminated and `line` is writable, as
    // CreateProcessW wants; null pointers take the defaults (this process's
    // environment and working folder).
    let is_started = unsafe {
        (usvfs.create_process_hooked)(
            application.as_ptr(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            FALSE,
            0,
            std::ptr::null(),
            std::ptr::null(),
            &mut startup,
            &mut process,
        )
    };
    if is_started == FALSE {
        return Err(mount_error("could not start the game with its mods"));
    }
    let mut exit_code = 0u32;
    // SAFETY: the handles come from a started process and are closed once.
    unsafe {
        WaitForSingleObject(process.hProcess, INFINITE);
        GetExitCodeProcess(process.hProcess, &mut exit_code);
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    // A game's launcher may start the game itself and exit at once.
    while usvfs.other_processes() > 0 {
        std::thread::sleep(PROCESS_POLL);
    }
    Ok(exit_code)
}

/// Runs `program` with the mods of the plan at `plan_path`, or as is
/// when there is no plan, and returns its exit code.
pub fn run_with(
    usvfs_dir: &Path,
    plan_path: &Path,
    program: &OsStr,
    arguments: &[OsString],
) -> Result<u32> {
    if !plan_path.exists() {
        let status = std::process::Command::new(program)
            .args(arguments)
            .status()
            .map_err(io_error(program))?;
        return Ok(status.code().map_or(1, |code| code.cast_unsigned()));
    }
    let plan = Plan::read(plan_path)?;
    plan.check()?;
    std::fs::create_dir_all(&plan.upper).map_err(io_error(&plan.upper))?;
    let usvfs = Usvfs::load(usvfs_dir)?;
    let instance = CString::new(format!("patina_{}", std::process::id()))
        .map_err(|error| ModError::InvalidPlan(error.to_string()))?;
    let _connection = usvfs.create(&instance)?;
    // Lowest priority first: a later link wins over an earlier one.
    for layer in plan.layers.iter().rev() {
        usvfs.link(
            &plan.layers_root.join(layer),
            &plan.target,
            LINKFLAG_RECURSIVE,
        )?;
    }
    usvfs.link(
        &plan.upper,
        &plan.target,
        LINKFLAG_RECURSIVE | LINKFLAG_CREATETARGET,
    )?;
    start_and_wait(&usvfs, program, arguments)
}
