use anyhow::Result;
use padflow_core::PadButton;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionKind {
    Bluetooth,
    WirelessOrUsb,
    Wired,
}

impl ConnectionKind {
    pub fn label(self) -> &'static str {
        match self {
            ConnectionKind::Bluetooth => "蓝牙",
            ConnectionKind::WirelessOrUsb => "2.4G / USB",
            ConnectionKind::Wired => "USB 有线",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectedGamepadInfo {
    pub slot: u32,
    pub name: String,
    pub connection: ConnectionKind,
    pub battery: Option<String>,
}

impl ConnectedGamepadInfo {
    pub fn display_label(&self) -> String {
        match &self.battery {
            Some(bat) => format!(
                "[{}] {} (槽位 {} · 电量: {})",
                self.connection.label(),
                self.name,
                self.slot + 1,
                bat
            ),
            None => format!(
                "[{}] {} (槽位 {})",
                self.connection.label(),
                self.name,
                self.slot + 1
            ),
        }
    }
}

#[derive(Debug, Clone)]
pub enum GamepadEvent {
    Connected(ConnectedGamepadInfo),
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

#[cfg(windows)]
mod win_xinput {
    use super::*;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::UI::Input::{
        GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RIDI_DEVICENAME,
        RIM_TYPEHID,
    };
    use windows::Win32::UI::Input::XboxController::{
        BATTERY_DEVTYPE_GAMEPAD, BATTERY_LEVEL_EMPTY, BATTERY_LEVEL_FULL, BATTERY_LEVEL_LOW,
        BATTERY_LEVEL_MEDIUM, BATTERY_TYPE_WIRED, XINPUT_BATTERY_INFORMATION,
        XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_B, XINPUT_GAMEPAD_BACK, XINPUT_GAMEPAD_DPAD_DOWN,
        XINPUT_GAMEPAD_DPAD_LEFT, XINPUT_GAMEPAD_DPAD_RIGHT, XINPUT_GAMEPAD_DPAD_UP,
        XINPUT_GAMEPAD_LEFT_SHOULDER, XINPUT_GAMEPAD_LEFT_THUMB, XINPUT_GAMEPAD_RIGHT_SHOULDER,
        XINPUT_GAMEPAD_RIGHT_THUMB, XINPUT_GAMEPAD_START, XINPUT_GAMEPAD_X, XINPUT_GAMEPAD_Y,
        XINPUT_STATE, XInputGetBatteryInformation, XInputGetState,
    };

    /// Detect whether any active HID gamepad/controller is connected over Bluetooth
    /// by checking Raw Input device paths for Bluetooth HID UUID (`00001124`) or `bthenum`/`bthle`.
    fn has_bluetooth_gamepad_hid() -> bool {
        unsafe {
            let mut count: u32 = 0;
            let elem_size = size_of::<RAWINPUTDEVICELIST>() as u32;
            if GetRawInputDeviceList(None, &mut count, elem_size) != 0 || count == 0 {
                return false;
            }
            let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize];
            let got = GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut count, elem_size);
            if got == u32::MAX {
                return false;
            }

            for dev in list.into_iter().take(got as usize) {
                if dev.dwType != RIM_TYPEHID {
                    continue;
                }
                let mut name_len: u32 = 0;
                GetRawInputDeviceInfoW(Some(dev.hDevice), RIDI_DEVICENAME, None, &mut name_len);
                if name_len == 0 || name_len > 1024 {
                    continue;
                }
                let mut buf = vec![0u16; name_len as usize];
                let res = GetRawInputDeviceInfoW(
                    Some(dev.hDevice),
                    RIDI_DEVICENAME,
                    Some(buf.as_mut_ptr() as *mut c_void),
                    &mut name_len,
                );
                if res == u32::MAX {
                    continue;
                }
                let path = String::from_utf16_lossy(&buf).to_lowercase();
                // Standard Bluetooth HID service UUID (00001124) or BLE HID (00001812) / BTHENUM
                let is_bt = path.contains("00001124-0000-1000-8000-00805f9b34fb")
                    || path.contains("00001812-0000-1000-8000-00805f9b34fb")
                    || path.contains("bthenum")
                    || path.contains("bthledevice");
                // Common Xbox / Beitong / Gamepad VIDs over Bluetooth
                let is_gamepad_vid = path.contains("vid_045e")
                    || path.contains("vid&0002045e")
                    || path.contains("vid_20bc")
                    || path.contains("vid_054c")
                    || path.contains("vid_057e")
                    || path.contains("ig_");
                if is_bt && is_gamepad_vid {
                    return true;
                }
            }
            false
        }
    }

    fn query_gamepad_info(slot: u32, bt_present: bool) -> ConnectedGamepadInfo {
        let mut bat_info = XINPUT_BATTERY_INFORMATION::default();
        let bat_ok = unsafe {
            XInputGetBatteryInformation(slot, BATTERY_DEVTYPE_GAMEPAD, &mut bat_info)
                == ERROR_SUCCESS.0
        };

        let is_wired = bat_ok && bat_info.BatteryType == BATTERY_TYPE_WIRED;
        let connection = if is_wired {
            ConnectionKind::Wired
        } else if bt_present {
            ConnectionKind::Bluetooth
        } else {
            ConnectionKind::WirelessOrUsb
        };

        let battery = if bat_ok && !is_wired {
            match bat_info.BatteryLevel {
                l if l == BATTERY_LEVEL_EMPTY => Some("极低".to_string()),
                l if l == BATTERY_LEVEL_LOW => Some("低".to_string()),
                l if l == BATTERY_LEVEL_MEDIUM => Some("中".to_string()),
                l if l == BATTERY_LEVEL_FULL => Some("满电".to_string()),
                _ => None,
            }
        } else {
            None
        };

        let name = match connection {
            ConnectionKind::Bluetooth => "蓝牙 Xbox 兼容手柄".to_string(),
            ConnectionKind::Wired => "有线 Xbox 兼容手柄".to_string(),
            ConnectionKind::WirelessOrUsb => "Xbox 兼容手柄".to_string(),
        };

        ConnectedGamepadInfo {
            slot,
            name,
            connection,
            battery,
        }
    }

    fn normalize_thumb(val: i16) -> f32 {
        if val >= 0 {
            (val as f32) / 32767.0
        } else {
            (val as f32) / 32768.0
        }
    }

    pub struct PlatformGamepadReader {
        connected: [Option<ConnectedGamepadInfo>; 4],
        active_slot: Option<u32>,
        pressed: HashSet<PadButton>,
        sticks: StickState,
        lt_down: bool,
        rt_down: bool,
        last_meta_refresh: Instant,
    }

    impl PlatformGamepadReader {
        pub fn new() -> Result<Self> {
            let mut reader = Self {
                connected: [None, None, None, None],
                active_slot: None,
                pressed: HashSet::new(),
                sticks: StickState::default(),
                lt_down: false,
                rt_down: false,
                last_meta_refresh: Instant::now() - Duration::from_secs(10),
            };
            reader.refresh_connections_initial();
            Ok(reader)
        }

        fn refresh_connections_initial(&mut self) {
            let bt = has_bluetooth_gamepad_hid();
            for slot in 0..4u32 {
                let mut state = XINPUT_STATE::default();
                let res = unsafe { XInputGetState(slot, &mut state) };
                if res == ERROR_SUCCESS.0 {
                    let info = query_gamepad_info(slot, bt);
                    self.connected[slot as usize] = Some(info);
                    if self.active_slot.is_none() {
                        self.active_slot = Some(slot);
                    }
                }
            }
            self.last_meta_refresh = Instant::now();
        }

        pub fn connected_gamepads(&self) -> Vec<ConnectedGamepadInfo> {
            self.connected.iter().flatten().cloned().collect()
        }

        pub fn pressed_buttons(&self) -> &HashSet<PadButton> {
            &self.pressed
        }

        pub fn sticks(&self) -> &StickState {
            &self.sticks
        }

        pub fn poll_events(&mut self) -> Vec<GamepadEvent> {
            let mut out = Vec::new();
            let now = Instant::now();
            let should_refresh_meta =
                now.duration_since(self.last_meta_refresh) >= Duration::from_secs(2);
            let mut bt_cached: Option<bool> = None;

            let mut any_connected = false;
            let mut active_state: Option<(u32, XINPUT_STATE)> = None;

            for slot in 0..4u32 {
                let mut state = XINPUT_STATE::default();
                let res = unsafe { XInputGetState(slot, &mut state) };
                let idx = slot as usize;

                if res == ERROR_SUCCESS.0 {
                    any_connected = true;
                    if self.connected[idx].is_none() {
                        let bt = *bt_cached.get_or_insert_with(has_bluetooth_gamepad_hid);
                        let info = query_gamepad_info(slot, bt);
                        out.push(GamepadEvent::Connected(info.clone()));
                        self.connected[idx] = Some(info);
                        if self.active_slot.is_none() {
                            self.active_slot = Some(slot);
                        }
                    } else if should_refresh_meta {
                        let bt = *bt_cached.get_or_insert_with(has_bluetooth_gamepad_hid);
                        self.connected[idx] = Some(query_gamepad_info(slot, bt));
                    }

                    if self.active_slot == Some(slot) || active_state.is_none() {
                        active_state = Some((slot, state));
                    }
                } else if let Some(prev) = self.connected[idx].take() {
                    out.push(GamepadEvent::Disconnected(prev.display_label()));
                    if self.active_slot == Some(slot) {
                        self.active_slot = None;
                        self.pressed.clear();
                        self.lt_down = false;
                        self.rt_down = false;
                        self.sticks = StickState::default();
                    }
                }
            }

            if should_refresh_meta {
                self.last_meta_refresh = now;
            }

            if !any_connected {
                return out;
            }

            if let Some((slot, state)) = active_state {
                self.active_slot = Some(slot);
                let gp = state.Gamepad;

                self.sticks.left_x = normalize_thumb(gp.sThumbLX);
                self.sticks.left_y = normalize_thumb(gp.sThumbLY);
                self.sticks.right_x = normalize_thumb(gp.sThumbRX);
                self.sticks.right_y = normalize_thumb(gp.sThumbRY);

                let mask = gp.wButtons;
                let digital_map: &[(u16, PadButton)] = &[
                    (XINPUT_GAMEPAD_A.0, PadButton::South),
                    (XINPUT_GAMEPAD_B.0, PadButton::East),
                    (XINPUT_GAMEPAD_X.0, PadButton::West),
                    (XINPUT_GAMEPAD_Y.0, PadButton::North),
                    (XINPUT_GAMEPAD_LEFT_SHOULDER.0, PadButton::LeftBumper),
                    (XINPUT_GAMEPAD_RIGHT_SHOULDER.0, PadButton::RightBumper),
                    (XINPUT_GAMEPAD_BACK.0, PadButton::Select),
                    (XINPUT_GAMEPAD_START.0, PadButton::Start),
                    (XINPUT_GAMEPAD_LEFT_THUMB.0, PadButton::LeftStick),
                    (XINPUT_GAMEPAD_RIGHT_THUMB.0, PadButton::RightStick),
                    (XINPUT_GAMEPAD_DPAD_UP.0, PadButton::DPadUp),
                    (XINPUT_GAMEPAD_DPAD_DOWN.0, PadButton::DPadDown),
                    (XINPUT_GAMEPAD_DPAD_LEFT.0, PadButton::DPadLeft),
                    (XINPUT_GAMEPAD_DPAD_RIGHT.0, PadButton::DPadRight),
                ];

                for &(bit, pb) in digital_map {
                    let is_down = (mask.0 & bit) != 0;
                    if is_down {
                        if self.pressed.insert(pb) {
                            out.push(GamepadEvent::ButtonDown(pb));
                        }
                    } else if self.pressed.remove(&pb) {
                        out.push(GamepadEvent::ButtonUp(pb));
                    }
                }

                // Analog triggers (0..=255) with crisp hysteresis
                let lt = gp.bLeftTrigger;
                if !self.lt_down && lt > 110 {
                    self.lt_down = true;
                    self.pressed.insert(PadButton::LeftTrigger);
                    out.push(GamepadEvent::ButtonDown(PadButton::LeftTrigger));
                } else if self.lt_down && lt < 60 {
                    self.lt_down = false;
                    self.pressed.remove(&PadButton::LeftTrigger);
                    out.push(GamepadEvent::ButtonUp(PadButton::LeftTrigger));
                }

                let rt = gp.bRightTrigger;
                if !self.rt_down && rt > 110 {
                    self.rt_down = true;
                    self.pressed.insert(PadButton::RightTrigger);
                    out.push(GamepadEvent::ButtonDown(PadButton::RightTrigger));
                } else if self.rt_down && rt < 60 {
                    self.rt_down = false;
                    self.pressed.remove(&PadButton::RightTrigger);
                    out.push(GamepadEvent::ButtonUp(PadButton::RightTrigger));
                }
            }

            out
        }
    }
}

#[cfg(not(windows))]
mod unix_gilrs {
    use super::*;
    use anyhow::anyhow;
    use gilrs::{Axis, Button, Event, EventType, Gilrs};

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

    fn info_for_gamepad(slot: u32, name: &str) -> ConnectedGamepadInfo {
        let lower = name.to_lowercase();
        let connection = if lower.contains("wireless") || lower.contains("bluetooth") {
            ConnectionKind::Bluetooth
        } else {
            ConnectionKind::WirelessOrUsb
        };
        ConnectedGamepadInfo {
            slot,
            name: name.to_string(),
            connection,
            battery: None,
        }
    }

    pub struct PlatformGamepadReader {
        gilrs: Gilrs,
        pressed: HashSet<PadButton>,
        sticks: StickState,
        lt_down: bool,
        rt_down: bool,
    }

    impl PlatformGamepadReader {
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

        pub fn connected_gamepads(&self) -> Vec<ConnectedGamepadInfo> {
            self.gilrs
                .gamepads()
                .filter(|(_, gp)| gp.is_connected())
                .enumerate()
                .map(|(idx, (_, gp))| info_for_gamepad(idx as u32, gp.name()))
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
                        out.push(GamepadEvent::Connected(info_for_gamepad(0, &name)));
                    }
                    EventType::Disconnected => {
                        let name = self.gilrs.gamepad(id).name().to_string();
                        self.pressed.clear();
                        self.lt_down = false;
                        self.rt_down = false;
                        self.sticks = StickState::default();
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
}

#[cfg(windows)]
use win_xinput::PlatformGamepadReader;
#[cfg(not(windows))]
use unix_gilrs::PlatformGamepadReader;

pub struct GamepadReader {
    inner: PlatformGamepadReader,
}

impl GamepadReader {
    pub fn new() -> Result<Self> {
        Ok(Self {
            inner: PlatformGamepadReader::new()?,
        })
    }

    pub fn connected_gamepads(&self) -> Vec<ConnectedGamepadInfo> {
        self.inner.connected_gamepads()
    }

    pub fn pressed_buttons(&self) -> &HashSet<PadButton> {
        self.inner.pressed_buttons()
    }

    pub fn sticks(&self) -> &StickState {
        self.inner.sticks()
    }

    pub fn poll_events(&mut self) -> Vec<GamepadEvent> {
        self.inner.poll_events()
    }
}
