//! Turns physical button presses and gyro readings into what a layout asks
//! for, with no device in sight, so the rules are tested on their own.
//! The platform backends feed it and carry its outputs to virtual devices.

use patina_core::controller::{
    ActionSet, BindingTarget, ControllerLayout, GyroMode, KEY_NAMES, MouseButton, PadButton,
};

/// Mouse counts per degree turned at 100 % sensitivity.
const MOUSE_COUNTS_PER_DEGREE: f32 = 8.0;
/// Turning this fast pushes the right stick all the way at 100 %.
const STICK_FULL_SPEED_DEGREES: f32 = 180.0;
const PERCENT: f32 = 100.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Output {
    Button {
        button: PadButton,
        is_pressed: bool,
    },
    Key {
        key: &'static str,
        is_pressed: bool,
    },
    Mouse {
        button: MouseButton,
        is_pressed: bool,
    },
    MouseMove {
        x: i32,
        y: i32,
    },
    /// What the gyro adds to the right stick, -1 to 1; zero when it stops.
    GyroStick {
        x: f32,
        y: f32,
    },
}

/// What a pressed button did, so its release undoes exactly that.
#[derive(Debug, Clone)]
enum Pressed {
    Outputs(Vec<Output>),
    Layer,
    Nothing,
}

pub struct Mapper {
    layout: ControllerLayout,
    /// The set chosen by a switching binding.
    base_set: usize,
    /// Sets held by a button, newest last.
    layers: Vec<(usize, PadButton)>,
    pressed: Vec<(PadButton, Pressed)>,
    /// Mouse counts below one, kept for the next reading.
    remainder: (f32, f32),
    is_gyro_stick_on: bool,
}

/// The `KEY_NAMES` entry for `name`, so outputs can hold a `'static` name.
fn known_key(name: &str) -> Option<&'static str> {
    KEY_NAMES.iter().copied().find(|key| *key == name)
}

impl Mapper {
    /// `layout` must have passed `ControllerLayout::problem`.
    pub fn new(layout: ControllerLayout) -> Self {
        Self {
            layout,
            base_set: 0,
            layers: Vec::new(),
            pressed: Vec::new(),
            remainder: (0.0, 0.0),
            is_gyro_stick_on: false,
        }
    }

    pub fn active_set(&self) -> usize {
        self.layers.last().map_or(self.base_set, |(set, _)| *set)
    }

    fn set(&self) -> Option<&ActionSet> {
        self.layout.sets.get(self.active_set())
    }

    /// True when the active set binds `button`, so it does not pass through.
    pub fn is_bound(&self, button: PadButton) -> bool {
        self.set()
            .is_some_and(|set| set.bindings.iter().any(|binding| binding.from == button))
    }

    fn is_held(&self, button: PadButton) -> bool {
        self.pressed.iter().any(|(held, _)| *held == button)
    }

    pub fn button(&mut self, button: PadButton, is_pressed: bool) -> Vec<Output> {
        if is_pressed {
            self.press(button)
        } else {
            self.release(button)
        }
    }

    fn press(&mut self, button: PadButton) -> Vec<Output> {
        if self.is_held(button) {
            return Vec::new();
        }
        let target = self.set().and_then(|set| {
            set.bindings
                .iter()
                .find(|binding| binding.from == button)
                .map(|binding| binding.to.clone())
        });
        let gyro_before = self.gyro_mode();
        let (pressed, outputs) = match target {
            None => {
                let output = Output::Button {
                    button,
                    is_pressed: true,
                };
                (Pressed::Outputs(vec![output]), vec![output])
            }
            Some(BindingTarget::Button { button: to }) => {
                let output = Output::Button {
                    button: to,
                    is_pressed: true,
                };
                (Pressed::Outputs(vec![output]), vec![output])
            }
            Some(BindingTarget::Keys { keys }) => {
                let outputs: Vec<Output> = keys
                    .iter()
                    .filter_map(|key| known_key(key))
                    .map(|key| Output::Key {
                        key,
                        is_pressed: true,
                    })
                    .collect();
                (Pressed::Outputs(outputs.clone()), outputs)
            }
            Some(BindingTarget::Mouse { button: to }) => {
                let output = Output::Mouse {
                    button: to,
                    is_pressed: true,
                };
                (Pressed::Outputs(vec![output]), vec![output])
            }
            Some(BindingTarget::ActionSet { set, is_held }) => {
                let set = usize::from(set);
                if is_held {
                    self.layers.push((set, button));
                    (Pressed::Layer, Vec::new())
                } else {
                    self.base_set = set;
                    (Pressed::Nothing, Vec::new())
                }
            }
            Some(BindingTarget::Disabled) => (Pressed::Nothing, Vec::new()),
        };
        self.pressed.push((button, pressed));
        let mut outputs = outputs;
        outputs.extend(self.stop_gyro_stick_if_changed(gyro_before));
        outputs
    }

    fn release(&mut self, button: PadButton) -> Vec<Output> {
        let Some(index) = self.pressed.iter().position(|(held, _)| *held == button) else {
            return Vec::new();
        };
        let gyro_before = self.gyro_mode();
        let (_, pressed) = self.pressed.remove(index);
        let mut outputs: Vec<Output> = match pressed {
            // Keys come up in the reverse order they went down.
            Pressed::Outputs(outputs) => outputs.into_iter().rev().map(released).collect(),
            Pressed::Layer => {
                self.layers.retain(|(_, held)| *held != button);
                Vec::new()
            }
            Pressed::Nothing => Vec::new(),
        };
        outputs.extend(self.stop_gyro_stick_if_changed(gyro_before));
        outputs
    }

    fn gyro_mode(&self) -> GyroMode {
        self.set().map_or(GyroMode::Off, |set| set.gyro.mode)
    }

    /// Recenters the gyro's share of the stick when a set change ends it.
    fn stop_gyro_stick_if_changed(&mut self, before: GyroMode) -> Option<Output> {
        let is_stopped = before == GyroMode::RightStick && self.gyro_mode() != GyroMode::RightStick;
        self.stop_gyro_stick().filter(|_| is_stopped)
    }

    fn stop_gyro_stick(&mut self) -> Option<Output> {
        if !self.is_gyro_stick_on {
            return None;
        }
        self.is_gyro_stick_on = false;
        Some(Output::GyroStick { x: 0.0, y: 0.0 })
    }

    /// One gyro reading: turning right and tilting up are positive, in
    /// degrees per second, over `seconds` since the last reading.
    pub fn gyro(&mut self, yaw: f32, pitch: f32, seconds: f32) -> Vec<Output> {
        let Some(settings) = self.set().map(|set| set.gyro.clone()) else {
            return Vec::new();
        };
        let is_gated = settings.hold.is_some_and(|button| !self.is_held(button));
        if settings.mode == GyroMode::Off || is_gated {
            self.remainder = (0.0, 0.0);
            return self.stop_gyro_stick().into_iter().collect();
        }
        let scale = f32::from(settings.sensitivity) / PERCENT;
        let pitch = if settings.is_inverted_y {
            -pitch
        } else {
            pitch
        };
        match settings.mode {
            GyroMode::Off => Vec::new(),
            GyroMode::Mouse => {
                let counts = MOUSE_COUNTS_PER_DEGREE * scale * seconds;
                // Screen y grows downwards: tilting up moves the pointer up.
                let x = yaw * counts + self.remainder.0;
                let y = -pitch * counts + self.remainder.1;
                let (whole_x, whole_y) = (x.trunc(), y.trunc());
                self.remainder = (x - whole_x, y - whole_y);
                if whole_x == 0.0 && whole_y == 0.0 {
                    return Vec::new();
                }
                vec![Output::MouseMove {
                    x: whole_x as i32,
                    y: whole_y as i32,
                }]
            }
            GyroMode::RightStick => {
                self.is_gyro_stick_on = true;
                let stick =
                    |speed: f32| (speed * scale / STICK_FULL_SPEED_DEGREES).clamp(-1.0, 1.0);
                // A stick's y grows downwards too.
                vec![Output::GyroStick {
                    x: stick(yaw),
                    y: stick(-pitch),
                }]
            }
        }
    }

    /// Releases everything held, for when the device goes away.
    pub fn release_all(&mut self) -> Vec<Output> {
        let buttons: Vec<PadButton> = self.pressed.iter().map(|(button, _)| *button).collect();
        let mut outputs: Vec<Output> = buttons
            .into_iter()
            .rev()
            .flat_map(|button| self.release(button))
            .collect();
        outputs.extend(self.stop_gyro_stick());
        outputs
    }
}

fn released(output: Output) -> Output {
    match output {
        Output::Button { button, .. } => Output::Button {
            button,
            is_pressed: false,
        },
        Output::Key { key, .. } => Output::Key {
            key,
            is_pressed: false,
        },
        Output::Mouse { button, .. } => Output::Mouse {
            button,
            is_pressed: false,
        },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use patina_core::controller::{Binding, GyroSettings};

    use super::*;

    fn set(name: &str, bindings: Vec<Binding>, gyro: GyroSettings) -> ActionSet {
        ActionSet {
            name: name.to_owned(),
            bindings,
            gyro,
        }
    }

    fn bind(from: PadButton, to: BindingTarget) -> Binding {
        Binding { from, to }
    }

    fn layout() -> ControllerLayout {
        ControllerLayout {
            sets: vec![
                set(
                    "Play",
                    vec![
                        bind(
                            PadButton::South,
                            BindingTarget::Button {
                                button: PadButton::East,
                            },
                        ),
                        bind(
                            PadButton::Back,
                            BindingTarget::Keys {
                                keys: vec!["left_ctrl".to_owned(), "s".to_owned()],
                            },
                        ),
                        bind(
                            PadButton::LeftShoulder,
                            BindingTarget::ActionSet {
                                set: 1,
                                is_held: true,
                            },
                        ),
                        bind(PadButton::North, BindingTarget::Disabled),
                    ],
                    GyroSettings::default(),
                ),
                set(
                    "Aim",
                    vec![bind(
                        PadButton::South,
                        BindingTarget::Mouse {
                            button: MouseButton::Left,
                        },
                    )],
                    GyroSettings {
                        mode: GyroMode::RightStick,
                        ..GyroSettings::default()
                    },
                ),
            ],
        }
    }

    fn pressed(button: PadButton) -> Output {
        Output::Button {
            button,
            is_pressed: true,
        }
    }

    #[test]
    fn unbound_buttons_pass_through_and_bound_ones_remap() {
        let mut mapper = Mapper::new(layout());
        assert_eq!(
            mapper.button(PadButton::West, true),
            vec![pressed(PadButton::West)]
        );
        assert_eq!(
            mapper.button(PadButton::South, true),
            vec![pressed(PadButton::East)]
        );
        assert!(mapper.button(PadButton::North, true).is_empty(), "disabled");
        assert_eq!(
            mapper.button(PadButton::South, false),
            vec![Output::Button {
                button: PadButton::East,
                is_pressed: false
            }]
        );
    }

    #[test]
    fn key_shortcuts_release_in_reverse() {
        let mut mapper = Mapper::new(layout());
        let down = mapper.button(PadButton::Back, true);
        assert_eq!(
            down,
            vec![
                Output::Key {
                    key: "left_ctrl",
                    is_pressed: true
                },
                Output::Key {
                    key: "s",
                    is_pressed: true
                },
            ]
        );
        let up = mapper.button(PadButton::Back, false);
        assert_eq!(
            up,
            vec![
                Output::Key {
                    key: "s",
                    is_pressed: false
                },
                Output::Key {
                    key: "left_ctrl",
                    is_pressed: false
                },
            ]
        );
    }

    #[test]
    fn held_layers_change_bindings_and_releases_match_presses() {
        let mut mapper = Mapper::new(layout());
        mapper.button(PadButton::LeftShoulder, true);
        assert_eq!(mapper.active_set(), 1);
        assert_eq!(
            mapper.button(PadButton::South, true),
            vec![Output::Mouse {
                button: MouseButton::Left,
                is_pressed: true
            }]
        );
        // The gyro of the held set drives the stick.
        let stick = mapper.gyro(90.0, 0.0, 0.01);
        assert_eq!(stick, vec![Output::GyroStick { x: 0.5, y: 0.0 }]);
        // Letting go of the layer recentres the gyro stick.
        assert_eq!(
            mapper.button(PadButton::LeftShoulder, false),
            vec![Output::GyroStick { x: 0.0, y: 0.0 }]
        );
        assert_eq!(mapper.active_set(), 0);
        // South was pressed in the layer, so its release is the mouse's.
        assert_eq!(
            mapper.button(PadButton::South, false),
            vec![Output::Mouse {
                button: MouseButton::Left,
                is_pressed: false
            }]
        );
    }

    #[test]
    fn gyro_mouse_keeps_fractions_and_respects_its_hold_button() {
        let gyro = GyroSettings {
            mode: GyroMode::Mouse,
            hold: Some(PadButton::RightTrigger),
            ..GyroSettings::default()
        };
        let mut mapper = Mapper::new(ControllerLayout {
            sets: vec![set("Aim", Vec::new(), gyro)],
        });
        assert!(mapper.gyro(100.0, 0.0, 0.01).is_empty(), "not held");
        mapper.button(PadButton::RightTrigger, true);
        // 100 degrees a second for 10 ms at 8 counts a degree is 8 counts.
        assert_eq!(
            mapper.gyro(100.0, 10.0, 0.01),
            vec![Output::MouseMove { x: 8, y: 0 }]
        );
        // 0.8 counts of y were kept, so this reading crosses one.
        assert_eq!(
            mapper.gyro(0.0, 5.0, 0.01),
            vec![Output::MouseMove { x: 0, y: -1 }]
        );
    }

    #[test]
    fn releasing_everything_clears_held_outputs() {
        let mut mapper = Mapper::new(layout());
        mapper.button(PadButton::Back, true);
        mapper.button(PadButton::West, true);
        let outputs = mapper.release_all();
        assert_eq!(outputs.len(), 3);
        assert!(mapper.button(PadButton::West, false).is_empty());
    }
}
