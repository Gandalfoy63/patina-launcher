//! Linux remapping: Patina grabs the physical controller so nothing else
//! reads it, and replays it, remapped, through uinput as a virtual Xbox 360
//! pad plus a virtual keyboard and mouse for shortcuts and gyro aiming.
//!
//! Needs read access to the pad's `/dev/input/event*` node and write access
//! to `/dev/uinput`, which distributions give the seated user through the
//! `uaccess` udev rules that Steam's controller rules (`steam-devices`) add.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use evdev::uinput::VirtualDevice;
use evdev::{
    AbsInfo, AbsoluteAxisCode, AttributeSet, BusType, Device, EventSummary, EventType, InputEvent,
    InputId, KeyCode, PropType, RelativeAxisCode, UinputAbsSetup,
};
use patina_core::controller::{ControllerLayout, KEY_NAMES, MouseButton, PadButton};
use rustix::event::{PollFd, PollFlags, Timespec, poll};

use crate::InputError;
use crate::mapper::{Mapper, Output};

/// Names of Patina's own devices, so they are never taken for a pad.
pub const VIRTUAL_PAD_NAME: &str = "Patina virtual controller";
const VIRTUAL_KEYS_NAME: &str = "Patina virtual keyboard and mouse";
/// The virtual pad presents itself as a wired Xbox 360 controller, which
/// every game and SDL know.
const XBOX_360_VENDOR: u16 = 0x045e;
const XBOX_360_PRODUCT: u16 = 0x028e;
const XBOX_360_VERSION: u16 = 0x0110;
const VALVE_VENDOR: u16 = 0x28de;

const STICK_MAX: i32 = 32767;
const STICK_MIN: i32 = -32768;
const STICK_FUZZ: i32 = 16;
const STICK_FLAT: i32 = 128;
const TRIGGER_MAX: i32 = 255;
/// A trigger counts as pressed past half its travel, and released below 40 %.
const TRIGGER_PRESS: f32 = 0.5;
const TRIGGER_RELEASE: f32 = 0.4;
/// How often the thread looks at the stop flag when the pad is quiet.
const POLL_TIMEOUT: Duration = Duration::from_millis(100);
/// Longest gap between gyro readings that still counts as motion.
const MAX_GYRO_GAP_SECONDS: f32 = 0.05;

/// A physical controller Patina can remap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PadInfo {
    pub path: PathBuf,
    pub name: String,
    pub vendor: u16,
    pub product: u16,
    /// The pad's motion sensors, when its driver exposes them.
    pub motion_path: Option<PathBuf>,
}

fn is_pad(device: &Device) -> bool {
    let has_buttons = device
        .supported_keys()
        .is_some_and(|keys| keys.contains(KeyCode::BTN_SOUTH));
    let has_stick = device
        .supported_absolute_axes()
        .is_some_and(|axes| axes.contains(AbsoluteAxisCode::ABS_X));
    has_buttons && has_stick
}

fn is_motion_sensor(device: &Device) -> bool {
    device.properties().contains(PropType::ACCELEROMETER)
        && device
            .supported_absolute_axes()
            .is_some_and(|axes| axes.contains(AbsoluteAxisCode::ABS_RX))
}

/// Controllers on this computer, Patina's own left out.
pub fn list_pads() -> Vec<PadInfo> {
    let devices: Vec<(PathBuf, Device)> = evdev::enumerate().collect();
    let sensors: Vec<&(PathBuf, Device)> = devices
        .iter()
        .filter(|(_, device)| is_motion_sensor(device))
        .collect();
    devices
        .iter()
        .filter(|(_, device)| is_pad(device) && !is_motion_sensor(device))
        .filter(|(_, device)| {
            device
                .name()
                .is_none_or(|name| !name.starts_with("Patina "))
        })
        .map(|(path, device)| {
            // The driver gives both nodes the same unique id (the pad's
            // address) or the same physical path.
            let is_sibling = |sensor: &Device| {
                let same = |first: Option<&str>, second: Option<&str>| {
                    first.is_some_and(|first| !first.is_empty() && Some(first) == second)
                };
                same(sensor.unique_name(), device.unique_name())
                    || same(sensor.physical_path(), device.physical_path())
            };
            PadInfo {
                path: path.clone(),
                name: device.name().unwrap_or_default().to_owned(),
                vendor: device.input_id().vendor(),
                product: device.input_id().product(),
                motion_path: sensors
                    .iter()
                    .find(|(_, sensor)| is_sibling(sensor))
                    .map(|(path, _)| path.clone()),
            }
        })
        .collect()
}

/// Drivers that follow `xpad` and report the left face button as `BTN_X`
/// (the code of `BTN_NORTH`) and the top one as `BTN_Y` (`BTN_WEST`).
fn is_xpad_style(vendor: u16, name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    vendor == XBOX_360_VENDOR
        || vendor == VALVE_VENDOR
        || name.contains("xbox")
        || name.contains("x-box")
}

/// The button a physical key code means, by position.
pub fn decode_key(code: KeyCode, is_xpad: bool) -> Option<PadButton> {
    let button = match code {
        KeyCode::BTN_SOUTH => PadButton::South,
        KeyCode::BTN_EAST => PadButton::East,
        KeyCode::BTN_NORTH if is_xpad => PadButton::West,
        KeyCode::BTN_NORTH => PadButton::North,
        KeyCode::BTN_WEST if is_xpad => PadButton::North,
        KeyCode::BTN_WEST => PadButton::West,
        KeyCode::BTN_TL => PadButton::LeftShoulder,
        KeyCode::BTN_TR => PadButton::RightShoulder,
        KeyCode::BTN_TL2 => PadButton::LeftTrigger,
        KeyCode::BTN_TR2 => PadButton::RightTrigger,
        KeyCode::BTN_SELECT => PadButton::Back,
        KeyCode::BTN_START => PadButton::Start,
        KeyCode::BTN_MODE => PadButton::Guide,
        KeyCode::BTN_THUMBL => PadButton::LeftStick,
        KeyCode::BTN_THUMBR => PadButton::RightStick,
        KeyCode::BTN_DPAD_UP => PadButton::DpadUp,
        KeyCode::BTN_DPAD_DOWN => PadButton::DpadDown,
        KeyCode::BTN_DPAD_LEFT => PadButton::DpadLeft,
        KeyCode::BTN_DPAD_RIGHT => PadButton::DpadRight,
        _ => return None,
    };
    Some(button)
}

/// The virtual Xbox 360 pad's code for a face or shoulder button, as
/// `xpad` reports it. D-pad and triggers are axes there.
fn encode_button(button: PadButton) -> Option<KeyCode> {
    let code = match button {
        PadButton::South => KeyCode::BTN_SOUTH,
        PadButton::East => KeyCode::BTN_EAST,
        PadButton::West => KeyCode::BTN_NORTH,
        PadButton::North => KeyCode::BTN_WEST,
        PadButton::LeftShoulder => KeyCode::BTN_TL,
        PadButton::RightShoulder => KeyCode::BTN_TR,
        PadButton::Back => KeyCode::BTN_SELECT,
        PadButton::Start => KeyCode::BTN_START,
        PadButton::Guide => KeyCode::BTN_MODE,
        PadButton::LeftStick => KeyCode::BTN_THUMBL,
        PadButton::RightStick => KeyCode::BTN_THUMBR,
        PadButton::LeftTrigger
        | PadButton::RightTrigger
        | PadButton::DpadUp
        | PadButton::DpadDown
        | PadButton::DpadLeft
        | PadButton::DpadRight => return None,
    };
    Some(code)
}

pub fn key_code(name: &str) -> Option<KeyCode> {
    let code = match name {
        "a" => KeyCode::KEY_A,
        "b" => KeyCode::KEY_B,
        "c" => KeyCode::KEY_C,
        "d" => KeyCode::KEY_D,
        "e" => KeyCode::KEY_E,
        "f" => KeyCode::KEY_F,
        "g" => KeyCode::KEY_G,
        "h" => KeyCode::KEY_H,
        "i" => KeyCode::KEY_I,
        "j" => KeyCode::KEY_J,
        "k" => KeyCode::KEY_K,
        "l" => KeyCode::KEY_L,
        "m" => KeyCode::KEY_M,
        "n" => KeyCode::KEY_N,
        "o" => KeyCode::KEY_O,
        "p" => KeyCode::KEY_P,
        "q" => KeyCode::KEY_Q,
        "r" => KeyCode::KEY_R,
        "s" => KeyCode::KEY_S,
        "t" => KeyCode::KEY_T,
        "u" => KeyCode::KEY_U,
        "v" => KeyCode::KEY_V,
        "w" => KeyCode::KEY_W,
        "x" => KeyCode::KEY_X,
        "y" => KeyCode::KEY_Y,
        "z" => KeyCode::KEY_Z,
        "0" => KeyCode::KEY_0,
        "1" => KeyCode::KEY_1,
        "2" => KeyCode::KEY_2,
        "3" => KeyCode::KEY_3,
        "4" => KeyCode::KEY_4,
        "5" => KeyCode::KEY_5,
        "6" => KeyCode::KEY_6,
        "7" => KeyCode::KEY_7,
        "8" => KeyCode::KEY_8,
        "9" => KeyCode::KEY_9,
        "f1" => KeyCode::KEY_F1,
        "f2" => KeyCode::KEY_F2,
        "f3" => KeyCode::KEY_F3,
        "f4" => KeyCode::KEY_F4,
        "f5" => KeyCode::KEY_F5,
        "f6" => KeyCode::KEY_F6,
        "f7" => KeyCode::KEY_F7,
        "f8" => KeyCode::KEY_F8,
        "f9" => KeyCode::KEY_F9,
        "f10" => KeyCode::KEY_F10,
        "f11" => KeyCode::KEY_F11,
        "f12" => KeyCode::KEY_F12,
        "escape" => KeyCode::KEY_ESC,
        "enter" => KeyCode::KEY_ENTER,
        "space" => KeyCode::KEY_SPACE,
        "tab" => KeyCode::KEY_TAB,
        "backspace" => KeyCode::KEY_BACKSPACE,
        "up" => KeyCode::KEY_UP,
        "down" => KeyCode::KEY_DOWN,
        "left" => KeyCode::KEY_LEFT,
        "right" => KeyCode::KEY_RIGHT,
        "left_shift" => KeyCode::KEY_LEFTSHIFT,
        "left_ctrl" => KeyCode::KEY_LEFTCTRL,
        "left_alt" => KeyCode::KEY_LEFTALT,
        "page_up" => KeyCode::KEY_PAGEUP,
        "page_down" => KeyCode::KEY_PAGEDOWN,
        "home" => KeyCode::KEY_HOME,
        "end" => KeyCode::KEY_END,
        "insert" => KeyCode::KEY_INSERT,
        "delete" => KeyCode::KEY_DELETE,
        _ => return None,
    };
    Some(code)
}

fn mouse_code(button: MouseButton) -> KeyCode {
    match button {
        MouseButton::Left => KeyCode::BTN_LEFT,
        MouseButton::Right => KeyCode::BTN_RIGHT,
        MouseButton::Middle => KeyCode::BTN_MIDDLE,
    }
}

fn permission_error(path: &Path, error: std::io::Error) -> InputError {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        InputError::NoAccess(path.display().to_string())
    } else {
        InputError::Io(error)
    }
}

fn build_virtual_pad() -> std::io::Result<VirtualDevice> {
    let mut keys = AttributeSet::<KeyCode>::new();
    for button in PadButton::ALL {
        if let Some(code) = encode_button(button) {
            keys.insert(code);
        }
    }
    let stick = AbsInfo::new(0, STICK_MIN, STICK_MAX, STICK_FUZZ, STICK_FLAT, 0);
    let trigger = AbsInfo::new(0, 0, TRIGGER_MAX, 0, 0, 0);
    let hat = AbsInfo::new(0, -1, 1, 0, 0, 0);
    let mut builder = VirtualDevice::builder()?
        .name(VIRTUAL_PAD_NAME)
        .input_id(InputId::new(
            BusType::BUS_USB,
            XBOX_360_VENDOR,
            XBOX_360_PRODUCT,
            XBOX_360_VERSION,
        ))
        .with_keys(&keys)?;
    for (axis, info) in [
        (AbsoluteAxisCode::ABS_X, stick),
        (AbsoluteAxisCode::ABS_Y, stick),
        (AbsoluteAxisCode::ABS_RX, stick),
        (AbsoluteAxisCode::ABS_RY, stick),
        (AbsoluteAxisCode::ABS_Z, trigger),
        (AbsoluteAxisCode::ABS_RZ, trigger),
        (AbsoluteAxisCode::ABS_HAT0X, hat),
        (AbsoluteAxisCode::ABS_HAT0Y, hat),
    ] {
        builder = builder.with_absolute_axis(&UinputAbsSetup::new(axis, info))?;
    }
    builder.build()
}

fn build_virtual_keys() -> std::io::Result<VirtualDevice> {
    let mut keys = AttributeSet::<KeyCode>::new();
    for name in KEY_NAMES {
        if let Some(code) = key_code(name) {
            keys.insert(code);
        }
    }
    for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
        keys.insert(mouse_code(button));
    }
    let mut axes = AttributeSet::<RelativeAxisCode>::new();
    axes.insert(RelativeAxisCode::REL_X);
    axes.insert(RelativeAxisCode::REL_Y);
    VirtualDevice::builder()?
        .name(VIRTUAL_KEYS_NAME)
        .with_keys(&keys)?
        .with_relative_axes(&axes)?
        .build()
}

/// A remapping in progress; dropping it stops it and frees the pad.
pub struct Remapping {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Remapping {
    /// Grabs `pad` and starts replaying it through `layout`. `layout` must
    /// have passed `ControllerLayout::problem`.
    pub fn start(pad: &PadInfo, layout: ControllerLayout) -> Result<Self, InputError> {
        let mut device =
            Device::open(&pad.path).map_err(|error| permission_error(&pad.path, error))?;
        let motion = match &pad.motion_path {
            // Gyro is a bonus: a sensor that cannot be opened leaves it off.
            Some(path) => Device::open(path)
                .inspect_err(|error| tracing::info!(%error, "the controller's gyro is unavailable"))
                .ok(),
            None => None,
        };
        let uinput = Path::new("/dev/uinput");
        let virtual_pad = build_virtual_pad().map_err(|error| permission_error(uinput, error))?;
        let virtual_keys = build_virtual_keys().map_err(|error| permission_error(uinput, error))?;
        device.grab()?;
        device.set_nonblocking(true)?;
        if let Some(motion) = &motion {
            motion.set_nonblocking(true)?;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let gyro = GyroReading::new(motion.as_ref());
        let mut session = Session {
            axes: Axes::read(&device),
            device,
            motion,
            virtual_pad,
            virtual_keys,
            mapper: Mapper::new(layout),
            is_xpad: is_xpad_style(pad.vendor, &pad.name),
            hat: (0, 0),
            triggers: [false; 2],
            right_stick: (0.0, 0.0),
            gyro_stick: (0.0, 0.0),
            gyro,
        };
        let thread_stop = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("patina-remap".into())
            .spawn(move || {
                if let Err(error) = session.run(&thread_stop) {
                    tracing::warn!(%error, "controller remapping stopped");
                }
                session.finish();
            })?;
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

/// The ranges of the physical pad's axes, to bring them to -1..1 or 0..1.
#[derive(Debug, Clone, Copy)]
struct Range {
    minimum: i32,
    maximum: i32,
}

impl Range {
    fn unit(self, value: i32) -> f32 {
        let span = (self.maximum - self.minimum).max(1) as f32;
        ((value - self.minimum) as f32 / span).clamp(0.0, 1.0)
    }

    fn signed(self, value: i32) -> f32 {
        self.unit(value) * 2.0 - 1.0
    }
}

struct Axes {
    ranges: Vec<(AbsoluteAxisCode, Range)>,
}

impl Axes {
    fn read(device: &Device) -> Self {
        let ranges = device
            .get_absinfo()
            .map(|infos| {
                infos
                    .map(|(code, info)| {
                        (
                            code,
                            Range {
                                minimum: info.minimum(),
                                maximum: info.maximum(),
                            },
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self { ranges }
    }

    fn range(&self, code: AbsoluteAxisCode) -> Range {
        self.ranges.iter().find(|(axis, _)| *axis == code).map_or(
            Range {
                minimum: STICK_MIN,
                maximum: STICK_MAX,
            },
            |(_, range)| *range,
        )
    }
}

/// Angular speeds read since the last report, in sensor units.
#[derive(Debug)]
struct GyroReading {
    pitch: i32,
    yaw: i32,
    /// Sensor units per degree a second, for pitch and yaw.
    units: (f32, f32),
    last_report: Option<Instant>,
}

impl GyroReading {
    fn new(motion: Option<&Device>) -> Self {
        let units = |code: AbsoluteAxisCode| {
            motion
                .and_then(|motion| motion.get_absinfo().ok())
                .and_then(|mut infos| infos.find(|(axis, _)| *axis == code))
                .map_or(1.0, |(_, info)| info.resolution().max(1) as f32)
        };
        Self {
            pitch: 0,
            yaw: 0,
            units: (
                units(AbsoluteAxisCode::ABS_RX),
                units(AbsoluteAxisCode::ABS_RY),
            ),
            last_report: None,
        }
    }
}

struct Session {
    device: Device,
    motion: Option<Device>,
    virtual_pad: VirtualDevice,
    virtual_keys: VirtualDevice,
    mapper: Mapper,
    axes: Axes,
    is_xpad: bool,
    hat: (i32, i32),
    /// Whether each trigger is past its press point.
    triggers: [bool; 2],
    right_stick: (f32, f32),
    gyro_stick: (f32, f32),
    gyro: GyroReading,
}

fn stick_value(value: f32) -> i32 {
    (value.clamp(-1.0, 1.0) * STICK_MAX as f32) as i32
}

impl Session {
    fn run(&mut self, stop: &AtomicBool) -> Result<(), InputError> {
        let timeout = Timespec::try_from(POLL_TIMEOUT).unwrap_or_default();
        while !stop.load(Ordering::Relaxed) {
            let mut fds = vec![PollFd::new(&self.device, PollFlags::IN)];
            if let Some(motion) = &self.motion {
                fds.push(PollFd::new(motion, PollFlags::IN));
            }
            poll(&mut fds, Some(&timeout)).map_err(std::io::Error::from)?;
            let is_gone = fds
                .iter()
                .any(|fd| fd.revents().intersects(PollFlags::HUP | PollFlags::ERR));
            drop(fds);
            if is_gone {
                return Err(InputError::DeviceGone);
            }
            self.read_pad()?;
            self.read_motion();
        }
        Ok(())
    }

    fn read_pad(&mut self) -> Result<(), InputError> {
        let events: Vec<InputEvent> = match self.device.fetch_events() {
            Ok(events) => events.collect(),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return Ok(()),
            Err(error) => return Err(InputError::Io(error)),
        };
        let mut outputs = Vec::new();
        for event in events {
            match event.destructure() {
                EventSummary::Key(_, code, value) => {
                    // 2 is a key repeat, which pads do not send.
                    if let Some(button) = decode_key(code, self.is_xpad)
                        && value != 2
                    {
                        outputs.extend(self.mapper.button(button, value == 1));
                    }
                }
                EventSummary::AbsoluteAxis(_, code, value) => {
                    outputs.extend(self.axis(code, value));
                }
                _ => {}
            }
        }
        self.apply(&outputs)
    }

    fn axis(&mut self, code: AbsoluteAxisCode, value: i32) -> Vec<Output> {
        let range = self.axes.range(code);
        match code {
            AbsoluteAxisCode::ABS_X | AbsoluteAxisCode::ABS_Y => {
                let event = InputEvent::new(
                    EventType::ABSOLUTE.0,
                    code.0,
                    stick_value(range.signed(value)),
                );
                self.emit_pad(&[event]);
                Vec::new()
            }
            AbsoluteAxisCode::ABS_RX => {
                self.right_stick.0 = range.signed(value);
                self.emit_right_stick();
                Vec::new()
            }
            AbsoluteAxisCode::ABS_RY => {
                self.right_stick.1 = range.signed(value);
                self.emit_right_stick();
                Vec::new()
            }
            AbsoluteAxisCode::ABS_Z => self.trigger(0, PadButton::LeftTrigger, range.unit(value)),
            AbsoluteAxisCode::ABS_RZ => self.trigger(1, PadButton::RightTrigger, range.unit(value)),
            AbsoluteAxisCode::ABS_HAT0X => self.dpad(
                value.signum(),
                self.hat.1,
                PadButton::DpadLeft,
                PadButton::DpadRight,
            ),
            AbsoluteAxisCode::ABS_HAT0Y => self.dpad(
                self.hat.0,
                value.signum(),
                PadButton::DpadUp,
                PadButton::DpadDown,
            ),
            _ => Vec::new(),
        }
    }

    /// An analog trigger passes through unless the active set binds it.
    fn trigger(&mut self, index: usize, button: PadButton, travel: f32) -> Vec<Output> {
        if !self.mapper.is_bound(button) {
            let code = if index == 0 {
                AbsoluteAxisCode::ABS_Z
            } else {
                AbsoluteAxisCode::ABS_RZ
            };
            let value = (travel * TRIGGER_MAX as f32) as i32;
            self.emit_pad(&[InputEvent::new(EventType::ABSOLUTE.0, code.0, value)]);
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

    /// The hat moved: release the direction it left, press the new one.
    fn dpad(&mut self, x: i32, y: i32, negative: PadButton, positive: PadButton) -> Vec<Output> {
        let (old, new) = if negative == PadButton::DpadLeft {
            (self.hat.0, x)
        } else {
            (self.hat.1, y)
        };
        self.hat = (x, y);
        let mut outputs = Vec::new();
        let direction = |value: i32| match value {
            -1 => Some(negative),
            1 => Some(positive),
            _ => None,
        };
        if old != new {
            if let Some(button) = direction(old) {
                outputs.extend(self.mapper.button(button, false));
            }
            if let Some(button) = direction(new) {
                outputs.extend(self.mapper.button(button, true));
            }
        }
        outputs
    }

    fn read_motion(&mut self) {
        let Some(motion) = &mut self.motion else {
            return;
        };
        let fetched: std::io::Result<Vec<InputEvent>> =
            motion.fetch_events().map(|events| events.collect());
        let events = match fetched {
            Ok(events) => events,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return,
            Err(error) => {
                tracing::info!(%error, "the controller's gyro stopped");
                self.motion = None;
                return;
            }
        };
        let mut outputs = Vec::new();
        for event in events {
            match event.destructure() {
                // The pad's x axis is its pitch and y its yaw (DualShock 4
                // and DualSense through hid-playstation, Switch pads through
                // hid-nintendo); a turn to the right reads negative.
                EventSummary::AbsoluteAxis(_, AbsoluteAxisCode::ABS_RX, value) => {
                    self.gyro.pitch = value;
                }
                EventSummary::AbsoluteAxis(_, AbsoluteAxisCode::ABS_RY, value) => {
                    self.gyro.yaw = value;
                }
                EventSummary::Synchronization(..) => {
                    let now = Instant::now();
                    let seconds = self.gyro.last_report.map_or(0.0, |last| {
                        now.duration_since(last)
                            .as_secs_f32()
                            .min(MAX_GYRO_GAP_SECONDS)
                    });
                    self.gyro.last_report = Some(now);
                    let yaw = -(self.gyro.yaw as f32) / self.gyro.units.1;
                    let pitch = self.gyro.pitch as f32 / self.gyro.units.0;
                    outputs.extend(self.mapper.gyro(yaw, pitch, seconds));
                }
                _ => {}
            }
        }
        if let Err(error) = self.apply(&outputs) {
            tracing::info!(%error, "could not send gyro motion");
        }
    }

    fn emit_pad(&mut self, events: &[InputEvent]) {
        if let Err(error) = self.virtual_pad.emit(events) {
            tracing::debug!(%error, "the virtual controller dropped an event");
        }
    }

    fn emit_right_stick(&mut self) {
        let x = stick_value(self.right_stick.0 + self.gyro_stick.0);
        let y = stick_value(self.right_stick.1 + self.gyro_stick.1);
        self.emit_pad(&[
            InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RX.0, x),
            InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RY.0, y),
        ]);
    }

    fn apply(&mut self, outputs: &[Output]) -> Result<(), InputError> {
        let mut keys = Vec::new();
        for output in outputs {
            match *output {
                Output::Button { button, is_pressed } => self.press_virtual(button, is_pressed),
                Output::Key { key, is_pressed } => {
                    if let Some(code) = key_code(key) {
                        keys.push(InputEvent::new(
                            EventType::KEY.0,
                            code.0,
                            i32::from(is_pressed),
                        ));
                    }
                }
                Output::Mouse { button, is_pressed } => {
                    let code = mouse_code(button);
                    keys.push(InputEvent::new(
                        EventType::KEY.0,
                        code.0,
                        i32::from(is_pressed),
                    ));
                }
                Output::MouseMove { x, y } => {
                    keys.push(InputEvent::new(
                        EventType::RELATIVE.0,
                        RelativeAxisCode::REL_X.0,
                        x,
                    ));
                    keys.push(InputEvent::new(
                        EventType::RELATIVE.0,
                        RelativeAxisCode::REL_Y.0,
                        y,
                    ));
                }
                Output::GyroStick { x, y } => {
                    self.gyro_stick = (x, y);
                    self.emit_right_stick();
                }
            }
        }
        // Each key gets its own report, so a shortcut's keys arrive in order.
        for event in keys {
            self.virtual_keys.emit(&[event])?;
        }
        Ok(())
    }

    fn press_virtual(&mut self, button: PadButton, is_pressed: bool) {
        let axis = |code: AbsoluteAxisCode, value: i32| {
            InputEvent::new(EventType::ABSOLUTE.0, code.0, value)
        };
        let event = match button {
            PadButton::LeftTrigger => axis(
                AbsoluteAxisCode::ABS_Z,
                if is_pressed { TRIGGER_MAX } else { 0 },
            ),
            PadButton::RightTrigger => axis(
                AbsoluteAxisCode::ABS_RZ,
                if is_pressed { TRIGGER_MAX } else { 0 },
            ),
            PadButton::DpadLeft | PadButton::DpadRight => {
                let value = match (button, is_pressed) {
                    (_, false) => 0,
                    (PadButton::DpadLeft, true) => -1,
                    _ => 1,
                };
                axis(AbsoluteAxisCode::ABS_HAT0X, value)
            }
            PadButton::DpadUp | PadButton::DpadDown => {
                let value = match (button, is_pressed) {
                    (_, false) => 0,
                    (PadButton::DpadUp, true) => -1,
                    _ => 1,
                };
                axis(AbsoluteAxisCode::ABS_HAT0Y, value)
            }
            _ => match encode_button(button) {
                Some(code) => InputEvent::new(EventType::KEY.0, code.0, i32::from(is_pressed)),
                None => return,
            },
        };
        self.emit_pad(&[event]);
    }

    /// Lets go of every held output and of the pad.
    fn finish(&mut self) {
        let outputs = self.mapper.release_all();
        if let Err(error) = self.apply(&outputs) {
            tracing::debug!(%error, "could not release the remapped buttons");
        }
        if let Err(error) = self.device.ungrab() {
            tracing::debug!(%error, "the controller was already released");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xpad_face_buttons_are_read_by_position() {
        assert_eq!(decode_key(KeyCode::BTN_NORTH, true), Some(PadButton::West));
        assert_eq!(decode_key(KeyCode::BTN_WEST, true), Some(PadButton::North));
        assert_eq!(
            decode_key(KeyCode::BTN_NORTH, false),
            Some(PadButton::North)
        );
        // The virtual pad speaks xpad, so a position survives the round trip.
        for button in [PadButton::North, PadButton::West, PadButton::South] {
            let code = encode_button(button).unwrap();
            assert_eq!(decode_key(code, true), Some(button));
        }
    }

    #[test]
    fn every_key_name_has_a_code() {
        for name in KEY_NAMES {
            assert!(key_code(name).is_some(), "{name}");
        }
    }

    #[test]
    fn axes_are_brought_to_unit_ranges() {
        let byte = Range {
            minimum: 0,
            maximum: 255,
        };
        assert!((byte.signed(255) - 1.0).abs() < f32::EPSILON);
        assert!((byte.signed(0) + 1.0).abs() < f32::EPSILON);
        assert_eq!(stick_value(2.0), STICK_MAX);
        assert!(is_xpad_style(0x1234, "Generic X-Box pad"));
        assert!(!is_xpad_style(
            0x054c,
            "Sony Interactive Entertainment DualSense"
        ));
    }
}
