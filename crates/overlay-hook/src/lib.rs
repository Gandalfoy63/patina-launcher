//! Patina's overlay drawn inside a game, for exclusive fullscreen on Windows.
//!
//! The launcher loads this DLL only into a game the person opted in and in
//! which it found no anti-cheat (`docs/decisions.md`). It hooks the renderer
//! the game already loaded (DirectX 12, 11, 9 or OpenGL; Vulkan is not
//! supported and keeps the overlay window), reads what to show from the
//! launcher's snapshot next to the DLL, and starts Patina with a flag for
//! its buttons. It writes nothing else and reads nothing from the game.
#![cfg(windows)]

use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};

use hudhook::hooks::dx9::ImguiDx9Hooks;
use hudhook::hooks::dx11::ImguiDx11Hooks;
use hudhook::hooks::dx12::ImguiDx12Hooks;
use hudhook::hooks::opengl3::ImguiOpenGl3Hooks;
use hudhook::imgui::{Condition, Context, Key, Ui, WindowFlags};
use hudhook::windows::Win32::Foundation::HINSTANCE;
use hudhook::windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
use hudhook::windows::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use hudhook::windows::core::{BOOL, PCWSTR, w};
use hudhook::{Hudhook, ImguiRenderLoop, MessageFilter, RenderContext};
use patina_inject::snapshot::{
    HookStatus, SAVE_CLIP_FLAG, SCREENSHOT_FLAG, SNAPSHOT_FILE, Snapshot, hook_file, playing_for,
};

/// How often the snapshot file is looked at while the game draws.
const READ_INTERVAL: Duration = Duration::from_millis(250);
/// Long enough for any Windows path.
const MAX_PATH_UNITS: usize = 32_768;
const WINDOW_MARGIN: f32 = 24.0;
const WINDOW_OPACITY: f32 = 0.92;

#[derive(Clone, Copy)]
enum Renderer {
    Direct3D12,
    Direct3D11,
    Direct3D9,
    OpenGl,
}

struct Overlay {
    folder: PathBuf,
    process_id: u32,
    snapshot: Option<Snapshot>,
    seen_toggles: Option<u64>,
    is_visible: bool,
    last_read: Option<Instant>,
    last_modified: Option<SystemTime>,
    /// Shown in the overlay: there is nowhere else to report it.
    last_error: Option<String>,
}

impl Overlay {
    fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            process_id: std::process::id(),
            snapshot: None,
            seen_toggles: None,
            is_visible: false,
            last_read: None,
            last_modified: None,
            last_error: None,
        }
    }

    /// Picks up a new snapshot; a new toggle count shows or hides the overlay.
    fn refresh(&mut self) {
        if self
            .last_read
            .is_some_and(|read| read.elapsed() < READ_INTERVAL)
        {
            return;
        }
        self.last_read = Some(Instant::now());
        let path = self.folder.join(SNAPSHOT_FILE);
        let Ok(modified) = std::fs::metadata(&path).and_then(|metadata| metadata.modified()) else {
            return;
        };
        if self.last_modified == Some(modified) {
            return;
        }
        self.last_modified = Some(modified);
        let snapshot = match std::fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|text| {
                serde_json::from_str::<Snapshot>(&text).map_err(|error| error.to_string())
            }) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                self.last_error = Some(error);
                return;
            }
        };
        if snapshot.process_id != self.process_id {
            return;
        }
        match self.seen_toggles {
            // The launcher loads the overlay because the person asked for it.
            None => self.is_visible = true,
            Some(seen) if seen != snapshot.toggles => self.is_visible = !self.is_visible,
            Some(_) => {}
        }
        self.seen_toggles = Some(snapshot.toggles);
        self.snapshot = Some(snapshot);
    }

    fn start_launcher(&mut self, flag: &str) {
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        if let Err(error) = Command::new(&snapshot.launcher).arg(flag).spawn() {
            self.last_error = Some(error.to_string());
        }
    }

    fn draw(&mut self, ui: &Ui) {
        let Some(snapshot) = self.snapshot.clone() else {
            return;
        };
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |elapsed| {
                i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
            });
        let labels = &snapshot.labels;
        ui.window("Patina")
            .position([WINDOW_MARGIN, WINDOW_MARGIN], Condition::Always)
            .flags(
                WindowFlags::NO_DECORATION
                    | WindowFlags::ALWAYS_AUTO_RESIZE
                    | WindowFlags::NO_SAVED_SETTINGS
                    | WindowFlags::NO_MOVE,
            )
            .bg_alpha(WINDOW_OPACITY)
            .build(|| {
                ui.text(&snapshot.title);
                ui.text_disabled(playing_for(&labels.playing_for, now - snapshot.started_at));
                ui.separator();
                ui.text(&labels.friends);
                if snapshot.friends.is_empty() {
                    ui.text_disabled(&labels.no_friends);
                }
                for friend in &snapshot.friends {
                    ui.text(&friend.name);
                    ui.same_line();
                    ui.text_disabled(&friend.activity);
                }
                ui.separator();
                if snapshot.can_clip && ui.button(&labels.save_clip) {
                    self.start_launcher(SAVE_CLIP_FLAG);
                }
                if snapshot.can_clip {
                    ui.same_line();
                }
                if ui.button(&labels.screenshot) {
                    // Hidden first, so the picture shows the game alone.
                    self.is_visible = false;
                    self.start_launcher(SCREENSHOT_FLAG);
                }
                ui.same_line();
                if ui.button(&labels.close) {
                    self.is_visible = false;
                }
                if let Some(error) = &self.last_error {
                    ui.text_disabled(error);
                }
            });
    }
}

impl ImguiRenderLoop for Overlay {
    fn before_render<'a>(&'a mut self, context: &mut Context, _render: &'a mut dyn RenderContext) {
        self.refresh();
        // Games often hide the cursor; the overlay draws its own while open.
        context.io_mut().mouse_draw_cursor = self.is_visible;
    }

    fn render(&mut self, ui: &mut Ui) {
        if !self.is_visible {
            return;
        }
        if ui.is_key_pressed(Key::Escape) {
            self.is_visible = false;
            return;
        }
        self.draw(ui);
    }

    fn message_filter(&self, _io: &hudhook::imgui::Io) -> MessageFilter {
        // While open, input goes to the overlay and not to the game.
        if self.is_visible {
            MessageFilter::InputKeyboard | MessageFilter::InputMouse | MessageFilter::InputRaw
        } else {
            MessageFilter::empty()
        }
    }
}

fn is_loaded(name: PCWSTR) -> bool {
    // SAFETY: `name` is a static NUL-terminated wide string from `w!`.
    unsafe { GetModuleHandleW(name) }.is_ok()
}

/// The renderer the game loaded. DirectX 12 games often load DirectX 11
/// too, so 12 is tried first.
fn pick_renderer() -> Option<Renderer> {
    if is_loaded(w!("d3d12.dll")) {
        Some(Renderer::Direct3D12)
    } else if is_loaded(w!("d3d11.dll")) {
        Some(Renderer::Direct3D11)
    } else if is_loaded(w!("d3d9.dll")) {
        Some(Renderer::Direct3D9)
    } else if is_loaded(w!("opengl32.dll")) {
        Some(Renderer::OpenGl)
    } else {
        None
    }
}

fn library_folder(module: HINSTANCE) -> Option<PathBuf> {
    let mut buffer = vec![0_u16; MAX_PATH_UNITS];
    // SAFETY: `module` is this DLL, loaded while the call runs; the buffer is writable.
    let length = unsafe { GetModuleFileNameW(Some(module.into()), &mut buffer) } as usize;
    if length == 0 || length >= buffer.len() {
        return None;
    }
    let path = PathBuf::from(OsString::from_wide(&buffer[..length]));
    path.parent().map(Path::to_path_buf)
}

fn start(module: HINSTANCE) {
    let Some(folder) = library_folder(module) else {
        return;
    };
    let status = match pick_renderer() {
        Some(renderer) => {
            let overlay = Overlay::new(folder.clone());
            let builder = Hudhook::builder();
            let builder = match renderer {
                Renderer::Direct3D12 => builder.with::<ImguiDx12Hooks>(overlay),
                Renderer::Direct3D11 => builder.with::<ImguiDx11Hooks>(overlay),
                Renderer::Direct3D9 => builder.with::<ImguiDx9Hooks>(overlay),
                Renderer::OpenGl => builder.with::<ImguiOpenGl3Hooks>(overlay),
            };
            match builder.with_hmodule(module).build().apply() {
                Ok(()) => HookStatus::Active,
                Err(_) => HookStatus::Unsupported,
            }
        }
        None => HookStatus::Unsupported,
    };
    // The launcher waits for this file: when it cannot be written, the
    // launcher times out and shows the overlay window instead.
    if let Ok(text) = serde_json::to_string(&status) {
        let _ = std::fs::write(hook_file(&folder, std::process::id()), text);
    }
}

/// Windows calls this when the game loads the DLL. Nothing runs under the
/// loader lock: the work moves to a thread.
///
/// # Safety
///
/// Called by the Windows loader only.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(
    module: HINSTANCE,
    reason: u32,
    _reserved: *mut c_void,
) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        let module_address = module.0 as usize;
        std::thread::spawn(move || start(HINSTANCE(module_address as *mut c_void)));
    }
    BOOL(1)
}
