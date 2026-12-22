//! Windows remapping, only when the person picked ViGEmBus in settings
//! (`docs/decisions.md`, 2026-12-22). Patina reads the physical pad with
//! gilrs and plays it, remapped, through a ViGEmBus Xbox 360 pad; keys and
//! mouse buttons go through `SendInput`. Windows cannot hide the physical
//! pad from games without another driver (HidHide), so a game may see both;
//! there is no gyro, as XInput carries none.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use gilrs::{Axis, Button, EventType, GamepadId, Gilrs};
use patina_core::controller::{ControllerLayout, MouseButton, PadButton};
use vigem_client::{Client, TargetId, XButtons, XGamepad, Xbox360Wired};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEINPUT, MapVirtualKeyW, SendInput,
};

use crate::InputError;
use crate::mapper::{Mapper, Output};

const POLL_TIMEOUT: Duration = Duration::from_millis(100);
const TRIGGER_MAX: f32 = 255.0;
const STICK_MAX: f32 = 32767.0;
const TRIGGER_PRESS: f32 = 0.5;
const TRIGGER_RELEASE: f32 = 0.4;

/// A physical controller Patina can remap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PadInfo {
    pub name: String,
    pub vendor: u16,
    pub product: u16,
    uuid: [u8; 16],
}

/// True when ViGEmBus is installed and answers.
pub fn is_driver_installed() -> bool {
    Client::connect().is_ok()
}

pub fn list_pads() -> Vec<PadInfo> {
    let Ok(gilrs) = Gilrs::new() else {
        return Vec::new();
    };
    gilrs
        .gamepads()
        .map(|(_, pad)| PadInfo {
            name: pad.name().to_owned(),
            vendor: pad.vendor_id().unwrap_or_default(),
            product: pad.product_id().unwrap_or_default(),
            uuid: pad.uuid(),
        })
        .collect()
}

fn from_gilrs(button: Button) -> Option<PadButton> {
    let button = match button {
        Button::South => PadButton::South,
        Button::East => PadButton::East,
        Button::West => PadButton::West,
        Button::North => PadButton::North,
        Button::Select => PadButton::Back,
        Button::Mode => PadButton::Guide,
        Button::Start => PadButton::Start,
        Button::LeftThumb => PadButton::LeftStick,
        Button::RightThumb => PadButton::RightStick,
        Button::LeftTrigger => PadButton::LeftShoulder,
        Button::RightTrigger => PadButton::RightShoulder,
        Button::DPadUp => PadButton::DpadUp,
        Button::DPadDown => PadButton::DpadDown,
        Button::DPadLeft => PadButton::DpadLeft,
        Button::DPadRight => PadButton::DpadRight,
        _ => return None,
    };
    Some(button)
}

fn x_button(button: PadButton) -> u16 {
    match button {
        PadButton::South => XButtons::A,
        PadButton::East => XButtons::B,
        PadButton::West => XButtons::X,
        PadButton::North => XButtons::Y,
        PadButton::Back => XButtons::BACK,
        PadButton::Guide => XButtons::GUIDE,
        PadButton::Start => XButtons::START,
        PadButton::LeftStick => XButtons::LTHUMB,
        PadButton::RightStick => XButtons::RTHUMB,
        PadButton::LeftShoulder => XButtons::LB,
        PadButton::RightShoulder => XButtons::RB,
        PadButton::DpadUp => XButtons::UP,
        PadButton::DpadDown => XButtons::DOWN,
        PadButton::DpadLeft => XButtons::LEFT,
        PadButton::DpadRight => XButtons::RIGHT,
        PadButton::LeftTrigger | PadButton::RightTrigger => 0,
    }
}

/// The virtual-key code for a key name, and whether it is an extended key.
fn virtual_key(name: &str) -> Option<(u16, bool)> {
    let bytes = name.as_bytes();
    if let [character] = bytes {
        // Letters and digits share their ASCII upper-case codes.
        return character
            .is_ascii_alphanumeric()
            .then(|| (u16::from(character.to_ascii_uppercase()), false));
    }
    if let Some(number) = name
        .strip_prefix('f')
        .and_then(|rest| rest.parse::<u16>().ok())
    {
        const F1: u16 = 0x70;
        return (1..=12)
            .contains(&number)
            .then_some((F1 + number - 1, false));
    }
    let key = match name {
        "escape" => (0x1b, false),
        "enter" => (0x0d, false),
        "space" => (0x20, false),
        "tab" => (0x09, false),
        "backspace" => (0x08, false),
        "up" => (0x26, true),
        "down" => (0x28, true),
        "left" => (0x25, true),
        "right" => (0x27, true),
        "left_shift" => (0xa0, false),
        "left_ctrl" => (0xa2, false),
        "left_alt" => (0xa4, false),
        "page_up" => (0x21, true),
        "page_down" => (0x22, true),
        "home" => (0x24, true),
        "end" => (0x23, true),
        "insert" => (0x2d, true),
        "delete" => (0x2e, true),
        _ => return None,
    };
    Some(key)
}

fn send(inputs: &[INPUT]) {
    if inputs.is_empty() {
        return;
    }
    let count = u32::try_from(inputs.len()).unwrap_or(u32::MAX);
    let size = i32::try_from(std::mem::size_of::<INPUT>()).unwrap_or(i32::MAX);
    // SAFETY: `inputs` is a live slice of `count` initialised INPUT values
    // and `size` is the size of one, as SendInput requires.
    let sent = unsafe { SendInput(count, inputs.as_ptr(), size) };
    if sent != count {
        tracing::debug!("Windows took only part of the remapped input");
    }
}

fn key_input(name: &str, is_pressed: bool) -> Option<INPUT> {
    let (code, is_extended) = virtual_key(name)?;
    // SAFETY: MapVirtualKeyW only reads its two integer arguments.
    let scan = unsafe { MapVirtualKeyW(u32::from(code), MAPVK_VK_TO_VSC) };
    let mut flags = KEYEVENTF_SCANCODE;
    if is_extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if !is_pressed {
        flags |= KEYEVENTF_KEYUP;
    }
    Some(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: code,
                wScan: u16::try_from(scan).unwrap_or_default(),
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    })
}

fn mouse_input(dx: i32, dy: i32, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn mouse_button_flags(button: MouseButton, is_pressed: bool) -> u32 {
    match (button, is_pressed) {
        (MouseButton::Left, true) => MOUSEEVENTF_LEFTDOWN,
        (MouseButton::Left, false) => MOUSEEVENTF_LEFTUP,
        (MouseButton::Right, true) => MOUSEEVENTF_RIGHTDOWN,
        (MouseButton::Right, false) => MOUSEEVENTF_RIGHTUP,
        (MouseButton::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
        (MouseButton::Middle, false) => MOUSEEVENTF_MIDDLEUP,
    }
}

/// A remapping in progress; dropping it stops it and unplugs the virtual pad.
pub struct Remapping {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Remapping {
    pub fn start(pad: &PadInfo, layout: ControllerLayout) -> Result<Self, InputError> {
        let client = Client::connect().map_err(|_| InputError::Unsupported)?;
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let uuid = pad.uuid;
        let (ready_sender, ready) = std::sync::mpsc::channel::<Result<(), InputError>>();
        let thread = std::thread::Builder::new()
            .name("patina-remap".into())
            .spawn(move || {
                let mut gilrs = match Gilrs::new() {
                    Ok(gilrs) => gilrs,
                    Err(_) => {
                        let _ = ready_sender.send(Err(InputError::Unsupported));
                        return;
                    }
                };
                // The pad is found before the virtual one is plugged in,
                // which looks the same to gilrs.
                let Some(pad_id) = gilrs
                    .gamepads()
                    .find(|(_, gamepad)| gamepad.uuid() == uuid)
                    .map(|(id, _)| id)
                else {
                    let _ = ready_sender.send(Err(InputError::DeviceGone));
                    return;
                };
                let mut target = Xbox360Wired::new(client, TargetId::XBOX360_WIRED);
                if target.plugin().and_then(|()| target.wait_ready()).is_err() {
                    let _ = ready_sender.send(Err(InputError::Unsupported));
                    return;
                }
                let _ = ready_sender.send(Ok(()));
                let mut session = Session {
                    mapper: Mapper::new(layout),
                    target,
                    pad: XGamepad::default(),
                    buttons: 0,
                    triggers: [false; 2],
                };
                session.run(&mut gilrs, pad_id, &thread_stop);
                session.finish();
            })?;
        ready.recv().map_err(|_| InputError::Unsupported)??;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }

    pub fn is_running(&self) -> bool {
        self.thread
            .as_ref()
            .is_some_and(|thread| !thread.is_finished())
    }
}

impl Drop for Remapping {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::warn!("the remapping thread panicked");
        }
    }
}

struct Session {
    mapper: Mapper,
    target: Xbox360Wired<Client>,
    pad: XGamepad,
    /// Virtual buttons held, as XInput bits.
    buttons: u16,
    triggers: [bool; 2],
}

fn stick(value: f32) -> i16 {
    (value.clamp(-1.0, 1.0) * STICK_MAX) as i16
}

impl Session {
    fn run(&mut self, gilrs: &mut Gilrs, pad_id: GamepadId, stop: &AtomicBool) {
        while !stop.load(Ordering::Relaxed) {
            let Some(event) = gilrs.next_event_blocking(Some(POLL_TIMEOUT)) else {
                continue;
            };
            if event.id != pad_id {
                continue;
            }
            let outputs = match event.event {
                EventType::ButtonPressed(button, _) => from_gilrs(button)
                    .map(|button| self.mapper.button(button, true))
                    .unwrap_or_default(),
                EventType::ButtonReleased(button, _) => from_gilrs(button)
                    .map(|button| self.mapper.button(button, false))
                    .unwrap_or_default(),
                EventType::ButtonChanged(Button::LeftTrigger2, value, _) => {
                    self.trigger(0, PadButton::LeftTrigger, value)
                }
                EventType::ButtonChanged(Button::RightTrigger2, value, _) => {
                    self.trigger(1, PadButton::RightTrigger, value)
                }
                EventType::AxisChanged(axis, value, _) => {
                    match axis {
                        Axis::LeftStickX => self.pad.thumb_lx = stick(value),
                        Axis::LeftStickY => self.pad.thumb_ly = stick(value),
                        Axis::RightStickX => self.pad.thumb_rx = stick(value),
                        Axis::RightStickY => self.pad.thumb_ry = stick(value),
                        _ => {}
                    }
                    Vec::new()
                }
                EventType::Disconnected => {
                    tracing::info!("the remapped controller was disconnected");
                    return;
                }
                _ => Vec::new(),
            };
            self.apply(&outputs);
        }
    }

    fn trigger(&mut self, index: usize, button: PadButton, travel: f32) -> Vec<Output> {
        if !self.mapper.is_bound(button) {
            let value = (travel.clamp(0.0, 1.0) * TRIGGER_MAX) as u8;
            if index == 0 {
                self.pad.left_trigger = value;
            } else {
                self.pad.right_trigger = value;
            }
        }
        let was_pressed = self.triggers[index];
        let is_pressed = if was_pressed {
            travel >= TRIGGER_RELEASE
        } else {
            travel >= TRIGGER_PRESS
        };
        if is_pressed == was_pressed {
            return Vec::new();
        }
        self.triggers[index] = is_pressed;
        self.mapper.button(button, is_pressed)
    }

    fn apply(&mut self, outputs: &[Output]) {
        let mut inputs = Vec::new();
        for output in outputs {
            match *output {
                Output::Button { button, is_pressed } => {
                    let trigger = if is_pressed { u8::MAX } else { 0 };
                    match button {
                        PadButton::LeftTrigger => self.pad.left_trigger = trigger,
                        PadButton::RightTrigger => self.pad.right_trigger = trigger,
                        _ if is_pressed => self.buttons |= x_button(button),
                        _ => self.buttons &= !x_button(button),
                    }
                }
                Output::Key { key, is_pressed } => inputs.extend(key_input(key, is_pressed)),
                Output::Mouse { button, is_pressed } => {
                    inputs.push(mouse_input(0, 0, mouse_button_flags(button, is_pressed)));
                }
                Output::MouseMove { x, y } => inputs.push(mouse_input(x, y, MOUSEEVENTF_MOVE)),
                // No gyro on Windows.
                Output::GyroStick { .. } => {}
            }
        }
        send(&inputs);
        self.pad.buttons = XButtons(self.buttons);
        if let Err(error) = self.target.update(&self.pad) {
            tracing::debug!(%error, "the virtual controller dropped an update");
        }
    }

    fn finish(&mut self) {
        let outputs = self.mapper.release_all();
        self.apply(&outputs);
        if let Err(error) = self.target.unplug() {
            tracing::debug!(%error, "the virtual controller was already unplugged");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_name_has_a_virtual_key() {
        for name in patina_core::controller::KEY_NAMES {
            assert!(virtual_key(name).is_some(), "{name}");
        }
        assert_eq!(virtual_key("a"), Some((0x41, false)));
        assert_eq!(virtual_key("f12"), Some((0x7b, false)));
    }
}
