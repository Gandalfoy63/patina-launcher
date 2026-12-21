//! Loads Patina's overlay DLL into a running game, on Windows only.
//!
//! The launcher calls this only for a game the person opted in, after
//! checking it has no anti-cheat (`docs/decisions.md`). The DLL is loaded
//! the usual way: a remote thread in the game runs `LoadLibraryW` on its
//! path, so Windows maps and starts it like any other library.

use std::path::Path;
use std::time::Duration;

pub mod snapshot;

#[derive(Debug, thiserror::Error)]
pub enum InjectError {
    #[error("the overlay can be drawn inside games on Windows only")]
    NotWindows,
    #[error("the game is a 32-bit program, which the overlay does not support")]
    ThirtyTwoBit,
    #[error("the overlay library is missing")]
    MissingLibrary,
    #[error("the game did not load the overlay in time")]
    TimedOut,
    #[error("Windows refused: {0}")]
    Refused(#[from] std::io::Error),
}

/// Loads `library` into process `process_id`, waiting at most `timeout`.
pub fn inject(process_id: u32, library: &Path, timeout: Duration) -> Result<(), InjectError> {
    if !library.is_file() {
        return Err(InjectError::MissingLibrary);
    }
    platform::inject(process_id, library, timeout)
}

#[cfg(not(windows))]
mod platform {
    use super::*;

    pub fn inject(
        _process_id: u32,
        _library: &Path,
        _timeout: Duration,
    ) -> Result<(), InjectError> {
        Err(InjectError::NotWindows)
    }
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAllocEx, VirtualFreeEx,
    };
    use windows_sys::Win32::System::SystemInformation::{
        IMAGE_FILE_MACHINE, IMAGE_FILE_MACHINE_UNKNOWN,
    };
    use windows_sys::Win32::System::Threading::{
        CreateRemoteThread, IsWow64Process2, LPTHREAD_START_ROUTINE, OpenProcess,
        PROCESS_CREATE_THREAD, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_OPERATION,
        PROCESS_VM_WRITE, WaitForSingleObject,
    };

    use super::*;

    /// Closes a Win32 handle when dropped.
    struct Owned(HANDLE);

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: the handle came from a successful Win32 call and is closed once, here.
            unsafe { CloseHandle(self.0) };
        }
    }

    fn last_error() -> InjectError {
        InjectError::Refused(std::io::Error::last_os_error())
    }

    pub fn inject(process_id: u32, library: &Path, timeout: Duration) -> Result<(), InjectError> {
        let wide: Vec<u16> = library.as_os_str().encode_wide().chain([0]).collect();
        let byte_count = wide.len() * size_of::<u16>();
        let access = PROCESS_CREATE_THREAD
            | PROCESS_QUERY_LIMITED_INFORMATION
            | PROCESS_VM_OPERATION
            | PROCESS_VM_WRITE;
        // SAFETY: plain Win32 call; a null result is checked below.
        let process = unsafe { OpenProcess(access, 0, process_id) };
        if process.is_null() {
            return Err(last_error());
        }
        let process = Owned(process);

        let mut process_machine: IMAGE_FILE_MACHINE = 0;
        let mut native_machine: IMAGE_FILE_MACHINE = 0;
        // SAFETY: both pointers are to live locals of the declared type.
        if unsafe { IsWow64Process2(process.0, &mut process_machine, &mut native_machine) } == 0 {
            return Err(last_error());
        }
        // Anything but UNKNOWN means the game runs under WOW64: a 64-bit DLL cannot load there.
        if process_machine != IMAGE_FILE_MACHINE_UNKNOWN {
            return Err(InjectError::ThirtyTwoBit);
        }

        let kernel: Vec<u16> = "kernel32.dll".encode_utf16().chain([0]).collect();
        // SAFETY: `kernel` is a NUL-terminated UTF-16 string that outlives the call.
        let module = unsafe { GetModuleHandleW(kernel.as_ptr()) };
        if module.is_null() {
            return Err(last_error());
        }
        // SAFETY: `module` is kernel32, loaded in every process; the name is NUL-terminated.
        let Some(load_library) =
            (unsafe { GetProcAddress(module, c"LoadLibraryW".as_ptr().cast()) })
        else {
            return Err(last_error());
        };
        // SAFETY: LoadLibraryW takes one pointer and returns a pointer-sized
        // value, the shape of a thread routine under the x64 calling
        // convention; its exit code is the module handle cut to 32 bits.
        // kernel32 sits at the same address in every process of a boot.
        let start: LPTHREAD_START_ROUTINE = Some(unsafe {
            std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                unsafe extern "system" fn(*mut c_void) -> u32,
            >(load_library)
        });

        // SAFETY: allocation in the game's memory; a null result is checked below.
        let remote = unsafe {
            VirtualAllocEx(
                process.0,
                std::ptr::null(),
                byte_count,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_READWRITE,
            )
        };
        if remote.is_null() {
            return Err(last_error());
        }
        let mut written = 0_usize;
        // SAFETY: `remote` holds `byte_count` bytes and `wide` is that long.
        let is_written = unsafe {
            WriteProcessMemory(
                process.0,
                remote,
                wide.as_ptr().cast(),
                byte_count,
                &mut written,
            )
        } != 0;
        if !is_written || written != byte_count {
            let error = last_error();
            // SAFETY: nothing in the game uses `remote` yet.
            unsafe { VirtualFreeEx(process.0, remote, 0, MEM_RELEASE) };
            return Err(error);
        }

        // SAFETY: `start` is LoadLibraryW and `remote` holds its argument.
        let thread = unsafe {
            CreateRemoteThread(
                process.0,
                std::ptr::null(),
                0,
                start,
                remote,
                0,
                std::ptr::null_mut(),
            )
        };
        if thread.is_null() {
            let error = last_error();
            // SAFETY: no thread was started, so nothing reads `remote`.
            unsafe { VirtualFreeEx(process.0, remote, 0, MEM_RELEASE) };
            return Err(error);
        }
        let thread = Owned(thread);
        let milliseconds = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: `thread` is a live thread handle.
        if unsafe { WaitForSingleObject(thread.0, milliseconds) } != WAIT_OBJECT_0 {
            // The path stays allocated: the thread may still be reading it.
            return Err(InjectError::TimedOut);
        }
        // SAFETY: the thread has ended, so nothing reads `remote` any more.
        unsafe { VirtualFreeEx(process.0, remote, 0, MEM_RELEASE) };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_library_is_refused_before_touching_the_game() {
        let result = inject(
            std::process::id(),
            Path::new("no-such-overlay.dll"),
            Duration::from_secs(1),
        );
        assert!(matches!(result, Err(InjectError::MissingLibrary)));
    }
}
