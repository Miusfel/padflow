use anyhow::{Result, anyhow};
use gilrs::{Axis, Button, Event, EventType, Gilrs};
use padflow_core::PadButton;
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub enum GamepadEvent {
    Connected(String),
    Disconnected(String),
    ButtonDown(PadButton),
    ButtonUp(PadButton),
}

#[derive(Debug, Clone, Default)]
pub struct StickState {
    pub left_x: f32,
    pub left_y: f32,
    pub right_x: f32,
    pub right_y: f32,
}

pub struct GamepadReader {
    gilrs: Gilrs,
    pressed: HashSet<PadButton>,
    sticks: StickState,
    lt_down: bool,
    rt_down: bool,
}

impl GamepadReader {
    pub fn new() -> Result<Self> {
        let gilrs = Gilrs::new().map_err(|e| anyhow!("初始化手柄输入引擎失败: {e}"))?;
        Ok(Self {
            gilrs,
            pressed: HashSet::new(),
            sticks: StickState::default(),
            lt_down: false,
            rt_down: false,
        })
    }

    pub fn connected_names(&self) -> Vec<String> {
        self.gilrs
            .gamepads()
            .filter(|(_, gp)| gp.is_connected())
            .map(|(_, gp)| gp.name().to_string())
            .collect()
    }

    pub fn pressed_buttons(&self) -> &HashSet<PadButton> {
        &self.pressed
    }

    pub fn sticks(&self) -> &StickState {
        &self.sticks
    }

    pub fn poll_events(&mut self) -> Vec<GamepadEvent> {
        let mut out = Vec::new();
        while let Some(Event { id, event, .. }) = self.gilrs.next_event() {
            match event {
                EventType::Connected => {
                    let name = self.gilrs.gamepad(id).name().to_string();
                    out.push(GamepadEvent::Connected(name));
                }
                EventType::Disconnected => {
                    let name = self.gilrs.gamepad(id).name().to_string();
                    self.pressed.clear();
                    self.lt_down = false;
                    self.rt_down = false;
                    out.push(GamepadEvent::Disconnected(name));
                }
                EventType::ButtonPressed(btn, _) => match btn {
                    Button::LeftTrigger2 => {
                        if !self.lt_down {
                            self.lt_down = true;
                            self.pressed.insert(PadButton::LeftTrigger);
                            out.push(GamepadEvent::ButtonDown(PadButton::LeftTrigger));
                        }
                    }
                    Button::RightTrigger2 => {
                        if !self.rt_down {
                            self.rt_down = true;
                            self.pressed.insert(PadButton::RightTrigger);
                            out.push(GamepadEvent::ButtonDown(PadButton::RightTrigger));
                        }
                    }
                    _ => {
                        if let Some(pb) = map_button(btn)
                            && self.pressed.insert(pb)
                        {
                            out.push(GamepadEvent::ButtonDown(pb));
                        }
                    }
                },
                EventType::ButtonReleased(btn, _) => match btn {
                    Button::LeftTrigger2 => {
                        if self.lt_down {
                            self.lt_down = false;
                            self.pressed.remove(&PadButton::LeftTrigger);
                            out.push(GamepadEvent::ButtonUp(PadButton::LeftTrigger));
                        }
                    }
                    Button::RightTrigger2 => {
                        if self.rt_down {
                            self.rt_down = false;
                            self.pressed.remove(&PadButton::RightTrigger);
                            out.push(GamepadEvent::ButtonUp(PadButton::RightTrigger));
                        }
                    }
                    _ => {
                        if let Some(pb) = map_button(btn)
                            && self.pressed.remove(&pb)
                        {
                            out.push(GamepadEvent::ButtonUp(pb));
                        }
                    }
                },
                EventType::ButtonChanged(btn, val, _) => match btn {
                    Button::LeftTrigger2 => {
                        if !self.lt_down && val > 0.45 {
                            self.lt_down = true;
                            self.pressed.insert(PadButton::LeftTrigger);
                            out.push(GamepadEvent::ButtonDown(PadButton::LeftTrigger));
                        } else if self.lt_down && val < 0.25 {
                            self.lt_down = false;
                            self.pressed.remove(&PadButton::LeftTrigger);
                            out.push(GamepadEvent::ButtonUp(PadButton::LeftTrigger));
                        }
                    }
                    Button::RightTrigger2 => {
                        if !self.rt_down && val > 0.45 {
                            self.rt_down = true;
                            self.pressed.insert(PadButton::RightTrigger);
                            out.push(GamepadEvent::ButtonDown(PadButton::RightTrigger));
                        } else if self.rt_down && val < 0.25 {
                            self.rt_down = false;
                            self.pressed.remove(&PadButton::RightTrigger);
                            out.push(GamepadEvent::ButtonUp(PadButton::RightTrigger));
                        }
                    }
                    _ => {}
                },
                EventType::AxisChanged(axis, val, _) => match axis {
                    Axis::LeftStickX => self.sticks.left_x = val,
                    Axis::LeftStickY => self.sticks.left_y = val,
                    Axis::RightStickX => self.sticks.right_x = val,
                    Axis::RightStickY => self.sticks.right_y = val,
                    // Fallback for Bluetooth HID / WGI controllers reporting triggers on Z axes
                    Axis::LeftZ => {
                        if !self.lt_down && val > 0.45 {
                            self.lt_down = true;
                            self.pressed.insert(PadButton::LeftTrigger);
                            out.push(GamepadEvent::ButtonDown(PadButton::LeftTrigger));
                        } else if self.lt_down && val < 0.25 {
                            self.lt_down = false;
                            self.pressed.remove(&PadButton::LeftTrigger);
                            out.push(GamepadEvent::ButtonUp(PadButton::LeftTrigger));
                        }
                    }
                    Axis::RightZ => {
                        if !self.rt_down && val > 0.45 {
                            self.rt_down = true;
                            self.pressed.insert(PadButton::RightTrigger);
                            out.push(GamepadEvent::ButtonDown(PadButton::RightTrigger));
                        } else if self.rt_down && val < 0.25 {
                            self.rt_down = false;
                            self.pressed.remove(&PadButton::RightTrigger);
                            out.push(GamepadEvent::ButtonUp(PadButton::RightTrigger));
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        out
    }
}

fn map_button(btn: Button) -> Option<PadButton> {
    match btn {
        Button::South => Some(PadButton::South),
        Button::East => Some(PadButton::East),
        Button::West => Some(PadButton::West),
        Button::North => Some(PadButton::North),
        Button::LeftTrigger => Some(PadButton::LeftBumper),
        Button::RightTrigger => Some(PadButton::RightBumper),
        Button::Select => Some(PadButton::Select),
        Button::Start => Some(PadButton::Start),
        Button::LeftThumb => Some(PadButton::LeftStick),
        Button::RightThumb => Some(PadButton::RightStick),
        Button::DPadUp => Some(PadButton::DPadUp),
        Button::DPadDown => Some(PadButton::DPadDown),
        Button::DPadLeft => Some(PadButton::DPadLeft),
        Button::DPadRight => Some(PadButton::DPadRight),
        _ => None,
    }
}
