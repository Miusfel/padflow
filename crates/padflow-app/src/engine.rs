use padflow_core::{AppConfig, ButtonStateMachine, PadButton};
use padflow_input::{ConnectedGamepadInfo, GamepadEvent, GamepadReader, StickState};
use padflow_win::{ForegroundWindowInfo, InputInjector, SendInputInjector, get_foreground_window_info};
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct SharedState {
    pub config: AppConfig,
    pub selected_profile_idx: usize,
    pub active_profile_idx: usize,
    pub pause_when_self_focused: bool,
    pub connected_gamepads: Vec<ConnectedGamepadInfo>,
    pub pressed_buttons: HashSet<PadButton>,
    pub last_pressed_button: Option<PadButton>,
    pub sticks: StickState,
    pub foreground: ForegroundWindowInfo,
    pub logs: VecDeque<String>,
    pub engine_error: Option<String>,
}

impl SharedState {
    pub fn new(config: AppConfig) -> Self {
        Self {
            config,
            selected_profile_idx: 0,
            active_profile_idx: 0,
            pause_when_self_focused: true,
            connected_gamepads: Vec::new(),
            pressed_buttons: HashSet::new(),
            last_pressed_button: None,
            sticks: StickState::default(),
            foreground: ForegroundWindowInfo::default(),
            logs: VecDeque::with_capacity(64),
            engine_error: None,
        }
    }

    pub fn push_log(&mut self, msg: String) {
        if self.logs.len() >= 50 {
            self.logs.pop_front();
        }
        self.logs.push_back(msg);
    }
}

pub fn spawn_engine(shared: Arc<Mutex<SharedState>>) {
    thread::spawn(move || {
        let mut reader = match GamepadReader::new() {
            Ok(r) => r,
            Err(err) => {
                if let Ok(mut st) = shared.lock() {
                    st.engine_error = Some(err.to_string());
                    st.push_log(format!("引擎启动失败: {err}"));
                }
                return;
            }
        };

        let injector = SendInputInjector::new();
        let mut sm = ButtonStateMachine::new();
        let mut last_fg_check = Instant::now() - Duration::from_secs(1);
        let mut last_scroll = Instant::now();
        let mut left_stick_dir: i8 = 0; // -1 = down (next), 1 = up (prev), 0 = neutral
        let mut left_stick_hold_start: Option<Instant> = None;
        let mut last_sidebar_step = Instant::now();

        if let Ok(mut st) = shared.lock() {
            st.connected_gamepads = reader.connected_gamepads();
            if st.connected_gamepads.is_empty() {
                st.push_log("等待手柄连接（支持蓝牙 / 2.4G 接收器 / USB 有线）".to_string());
            } else {
                let names: Vec<String> = st
                    .connected_gamepads
                    .iter()
                    .map(|g| g.display_label())
                    .collect();
                st.push_log(format!("已检测到手柄: {}", names.join(", ")));
            }
        }

        loop {
            let now = Instant::now();
            let events = reader.poll_events();

            let fg_update = if now.duration_since(last_fg_check) >= Duration::from_millis(220) {
                last_fg_check = now;
                Some(get_foreground_window_info())
            } else {
                None
            };

            let (cfg, active_profile, should_inject) = {
                let mut st = match shared.lock() {
                    Ok(guard) => guard,
                    Err(_) => break,
                };

                if let Some(fg) = fg_update {
                    if fg != st.foreground {
                        padflow_win::hide_highlight();
                    }
                    if st.config.auto_switch_profile {
                        let resolved = st
                            .config
                            .resolve_profile_index(&fg.process_name, &fg.window_title);
                        st.active_profile_idx = resolved;
                    } else {
                        st.active_profile_idx =
                            st.selected_profile_idx.min(st.config.profiles.len().saturating_sub(1));
                    }
                    st.foreground = fg;
                }

                for ev in &events {
                    match ev {
                        GamepadEvent::Connected(info) => {
                            st.connected_gamepads = reader.connected_gamepads();
                            st.push_log(format!("手柄已连接: {}", info.display_label()));
                        }
                        GamepadEvent::Disconnected(name) => {
                            st.connected_gamepads = reader.connected_gamepads();
                            st.push_log(format!("手柄已断开: {name}"));
                            sm.clear();
                        }
                        GamepadEvent::ButtonDown(btn) => {
                            st.last_pressed_button = Some(*btn);
                        }
                        GamepadEvent::ButtonUp(_) => {}
                    }
                }

                // Periodically keep battery / Bluetooth badge synced
                st.connected_gamepads = reader.connected_gamepads();

                st.pressed_buttons = reader.pressed_buttons().clone();
                st.sticks = reader.sticks().clone();

                let self_focused = st
                    .foreground
                    .process_name
                    .to_lowercase()
                    .contains("padflow");
                let should_inject =
                    st.config.enabled && !(st.pause_when_self_focused && self_focused);

                let idx = st
                    .active_profile_idx
                    .min(st.config.profiles.len().saturating_sub(1));
                let profile = st.config.profiles[idx].clone();
                (st.config.clone(), profile, should_inject)
            };

            if should_inject {
                let mut triggered = Vec::new();
                for ev in events {
                    match ev {
                        GamepadEvent::ButtonDown(btn) => {
                            if let Some(act) = sm.on_button_down(btn, &active_profile, now) {
                                triggered.push(act);
                            }
                        }
                        GamepadEvent::ButtonUp(btn) => {
                            if let Some(act) = sm.on_button_up(btn, &active_profile) {
                                triggered.push(act);
                            }
                        }
                        _ => {}
                    }
                }
                triggered.extend(sm.tick(&active_profile, &cfg, now));

                for item in triggered {
                    if let Err(err) = injector.execute(&item.action) {
                        if let Ok(mut st) = shared.lock() {
                            st.push_log(format!("执行动作失败: {err}"));
                        }
                    } else if let Ok(mut st) = shared.lock() {
                        st.push_log(format!(
                            "[{}] {} ({}) → {}",
                            active_profile.name,
                            item.button.short_label(),
                            item.kind.label(),
                            item.action.summary()
                        ));
                    }
                }

                // Left stick vertical analog tilt -> proportional non-linear sidebar navigation
                if cfg.left_stick_sidebar_enabled {
                    let ly = reader.sticks().left_y;
                    let deadzone = cfg.stick_deadzone.clamp(0.15, 0.45);
                    let exit_thresh = deadzone * 0.75;
                    let new_dir = if ly > deadzone {
                        1
                    } else if ly < -deadzone {
                        -1
                    } else if ly.abs() < exit_thresh {
                        0
                    } else {
                        left_stick_dir
                    };

                    if new_dir == 0 {
                        // Instant stop on release
                        left_stick_dir = 0;
                        left_stick_hold_start = None;
                    } else {
                        let should_step = if new_dir != left_stick_dir {
                            // Crisp single step on initial flick
                            left_stick_dir = new_dir;
                            left_stick_hold_start = Some(now);
                            true
                        } else {
                            let hold_ms = left_stick_hold_start
                                .map(|t| now.duration_since(t).as_millis() as f32)
                                .unwrap_or(0.0);
                            // Short flick guard so a single tap never double-jumps
                            const FLICK_GUARD_MS: f32 = 240.0;
                            if hold_ms < FLICK_GUARD_MS {
                                false
                            } else {
                                // Pure analog deflection magnitude in [0.0, 1.0]:
                                // light push -> slow (~460ms/item), full push -> fast (~65ms/item)
                                let mag = ((ly.abs() - deadzone) / (1.0 - deadzone).max(0.1))
                                    .clamp(0.0, 1.0);
                                let speed_curve = mag.powf(1.8);
                                let interval_ms = (460.0 - (460.0 - 65.0) * speed_curve) as u64;
                                now.duration_since(last_sidebar_step)
                                    >= Duration::from_millis(interval_ms)
                            }
                        };

                        if should_step {
                            last_sidebar_step = now;
                            // Pushing stick UP (+1) -> previous item (-1); DOWN (-1) -> next item (+1)
                            let delta = if new_dir > 0 { -1 } else { 1 };
                            match padflow_win::uia::sidebar_move_focus(delta) {
                                Ok(name) => {
                                    if let Ok(mut st) = shared.lock() {
                                        st.push_log(format!(
                                            "[{}] 左摇杆{} (力度 {:.0}%) → 预选对话: {}",
                                            active_profile.name,
                                            if delta > 0 { "下" } else { "上" },
                                            (ly.abs() * 100.0).min(100.0),
                                            name
                                        ));
                                    }
                                }
                                Err(err) => {
                                    if let Ok(mut st) = shared.lock() {
                                        st.push_log(format!("左侧对话选择: {err}"));
                                    }
                                }
                            }
                        }
                    }
                } else {
                    left_stick_dir = 0;
                    left_stick_hold_start = None;
                }

                // Right stick vertical scrolling -> always scroll main chat area
                if cfg.stick_scroll_enabled {
                    let ry = reader.sticks().right_y;
                    if ry.abs() > cfg.stick_deadzone
                        && now.duration_since(last_scroll) >= Duration::from_millis(55)
                    {
                        last_scroll = now;
                        let notches = if ry > 0.0 { 2 } else { -2 };
                        let _ = injector.scroll_main_chat(notches);
                    }
                }
            } else {
                sm.clear();
            }

            thread::sleep(Duration::from_millis(8));
        }
    });
}
