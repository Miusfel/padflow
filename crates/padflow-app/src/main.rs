#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;

use eframe::egui;
use engine::{SharedState, spawn_engine};
use padflow_core::{
    Action, KeyCode, Modifier, PadButton, PresetAction, config_file_path, default_config,
    load_or_create_config, save_config,
};
use padflow_input::ConnectionKind;
use std::collections::HashSet;
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn main() -> eframe::Result {
    tracing_subscriber::fmt::init();

    let cfg = load_or_create_config().unwrap_or_else(|_| default_config());
    let shared = Arc::new(Mutex::new(SharedState::new(cfg)));
    spawn_engine(Arc::clone(&shared));

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("PadFlow — 手柄 AI 控制台 (北通鲲鹏20 / Antigravity / ChatGPT)")
            .with_inner_size([1060.0, 680.0])
            .with_min_inner_size([880.0, 580.0]),
        ..Default::default()
    };

    eframe::run_native(
        "PadFlow",
        native_options,
        Box::new(move |cc| {
            setup_chinese_fonts(&cc.egui_ctx);
            configure_style(&cc.egui_ctx);
            Ok(Box::new(PadFlowApp::new(shared)))
        }),
    )
}

fn setup_chinese_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    #[cfg(windows)]
    let candidates = [
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyh.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\simsun.ttc",
    ];
    #[cfg(target_os = "macos")]
    let candidates = [
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/STHeiti Light.ttc",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "/Library/Fonts/Arial Unicode.ttf",
    ];
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let candidates = [
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = fs::read(path) {
            fonts.font_data.insert(
                "sys_cjk".to_owned(),
                egui::FontData::from_owned(bytes).into(),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "sys_cjk".to_owned());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("sys_cjk".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

fn configure_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_corner_radius = egui::CornerRadius::same(10);
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(6);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(6);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(6);
    ctx.set_visuals(visuals);
}

struct PadFlowApp {
    shared: Arc<Mutex<SharedState>>,
    selected_button: PadButton,
    follow_physical_press: bool,
    status_toast: Option<String>,
}

impl PadFlowApp {
    fn new(shared: Arc<Mutex<SharedState>>) -> Self {
        Self {
            shared,
            selected_button: PadButton::West, // Default focus on X (quick delete)
            follow_physical_press: true,
            status_toast: None,
        }
    }
}

impl eframe::App for PadFlowApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(33));

        let mut st = match self.shared.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };

        if self.follow_physical_press
            && let Some(btn) = st.last_pressed_button.take()
        {
            self.selected_button = btn;
        }

        // Top control bar
        egui::TopBottomPanel::top("top_bar")
            .frame(egui::Frame::side_top_panel(&ctx.style()).inner_margin(10.0))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.heading("PadFlow");
                    ui.separator();

                    let enabled_label = if st.config.enabled {
                        "● 映射运行中"
                    } else {
                        "○ 映射已暂停"
                    };
                    if ui
                        .selectable_label(st.config.enabled, enabled_label)
                        .clicked()
                    {
                        st.config.enabled = !st.config.enabled;
                    }

                    ui.checkbox(&mut st.config.auto_switch_profile, "按前台窗口自动切换方案");
                    ui.checkbox(&mut st.pause_when_self_focused, "本窗口内暂停触发（方便改键）");
                    ui.checkbox(&mut st.config.left_stick_sidebar_enabled, "左摇杆选对话");
                    ui.checkbox(&mut st.config.stick_scroll_enabled, "右摇杆滚屏");

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("💾 保存配置").clicked() {
                            match save_config(&st.config) {
                                Ok(()) => {
                                    self.status_toast = Some(format!(
                                        "已保存至 {}",
                                        config_file_path().display()
                                    ));
                                }
                                Err(e) => {
                                    self.status_toast = Some(format!("保存失败: {e}"));
                                }
                            }
                        }
                        if ui.button("↺ 恢复默认").clicked() {
                            st.config = default_config();
                            st.selected_profile_idx = 0;
                            self.status_toast = Some("已恢复默认按键方案（请点击保存）".to_string());
                        }
                    });
                });

                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let (gp_status, color) = if st.connected_gamepads.is_empty() {
                        (
                            "未检测到手柄（支持蓝牙 / 2.4G 接收器 / 有线连接）".to_string(),
                            egui::Color32::from_rgb(245, 175, 80),
                        )
                    } else {
                        let any_bt = st
                            .connected_gamepads
                            .iter()
                            .any(|g| g.connection == ConnectionKind::Bluetooth);
                        let labels: Vec<String> = st
                            .connected_gamepads
                            .iter()
                            .map(|g| g.display_label())
                            .collect();
                        let icon = if any_bt { "🔵 " } else { "🟢 " };
                        let col = if any_bt {
                            egui::Color32::from_rgb(95, 185, 255)
                        } else {
                            egui::Color32::from_rgb(90, 220, 140)
                        };
                        (format!("{icon}{}", labels.join(" | ")), col)
                    };
                    ui.colored_label(color, gp_status);
                    ui.separator();
                    ui.label(format!(
                        "当前前台: {} ({})",
                        if st.foreground.process_name.is_empty() {
                            "-"
                        } else {
                            &st.foreground.process_name
                        },
                        st.config.profiles[st
                            .active_profile_idx
                            .min(st.config.profiles.len().saturating_sub(1))]
                        .name
                    ));
                    if let Some(toast) = &self.status_toast {
                        ui.separator();
                        ui.colored_label(egui::Color32::from_rgb(120, 195, 255), toast);
                    }
                });
            });

        // Bottom live log panel
        egui::TopBottomPanel::bottom("log_panel")
            .resizable(true)
            .default_height(110.0)
            .min_height(70.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("实时触发日志");
                    if ui.small_button("清空").clicked() {
                        st.logs.clear();
                    }
                });
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for line in &st.logs {
                            ui.label(egui::RichText::new(line).monospace().size(12.0));
                        }
                    });
            });

        // Left panel: Interactive Visual Gamepad + Button list
        egui::SidePanel::left("gamepad_panel")
            .resizable(true)
            .default_width(390.0)
            .min_width(340.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("交互式手柄视图（点击或按实体键选择）");
                });
                ui.checkbox(&mut self.follow_physical_press, "按实体手柄按键时自动选中改键");
                ui.add_space(6.0);

                let pressed_clone = st.pressed_buttons.clone();
                draw_gamepad_diagram(ui, &pressed_clone, &mut self.selected_button);

                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(
                        "提示：北通鲲鹏20背键 M1/M2 可在北通智控中映射到 L3/R3，\n即可在本软件中直接自定义为语音输入或一键删词。",
                    )
                    .weak()
                    .size(12.0),
                );

                ui.separator();
                ui.strong("当前方案按键一览");
                let p_idx = st
                    .selected_profile_idx
                    .min(st.config.profiles.len().saturating_sub(1));
                let profile_snapshot = st.config.profiles[p_idx].clone();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for btn in PadButton::ALL {
                        let binding = profile_snapshot.binding_for(btn);
                        let is_selected = self.selected_button == btn;
                        let is_down = st.pressed_buttons.contains(&btn);
                        let mut text = format!(
                            "{:<5} | {}",
                            btn.short_label(),
                            binding.on_press.summary()
                        );
                        if !binding.on_release.is_none() {
                            text.push_str(&format!("  [松开: {}]", binding.on_release.summary()));
                        }
                        if !binding.on_long_press.is_none() {
                            text.push_str(&format!("  [长按: {}]", binding.on_long_press.summary()));
                        }
                        let rt = if is_down {
                            egui::RichText::new(text).color(egui::Color32::from_rgb(90, 230, 150))
                        } else {
                            egui::RichText::new(text)
                        };
                        if ui.selectable_label(is_selected, rt).clicked() {
                            self.selected_button = btn;
                        }
                    }
                });
            });

        // Central panel: Profile tabs & Button binding editor
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.strong("配置方案：");
                for idx in 0..st.config.profiles.len() {
                    let is_active = st.active_profile_idx == idx;
                    let label = if is_active {
                        format!("★ {}", st.config.profiles[idx].name)
                    } else {
                        st.config.profiles[idx].name.clone()
                    };
                    if ui
                        .selectable_label(st.selected_profile_idx == idx, label)
                        .clicked()
                    {
                        st.selected_profile_idx = idx;
                    }
                }
            });

            ui.separator();

            let p_idx = st
                .selected_profile_idx
                .min(st.config.profiles.len().saturating_sub(1));

            // Profile match rules (for non-default profiles)
            if p_idx > 0 {
                let mut procs = st.config.profiles[p_idx].match_processes.join(", ");
                let mut titles = st.config.profiles[p_idx].match_title_contains.join(", ");
                ui.collapsing("应用自动识别规则（进程名 / 窗口标题关键词）", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("进程名 (逗号分隔):");
                        if ui.text_edit_singleline(&mut procs).changed() {
                            st.config.profiles[p_idx].match_processes = procs
                                .split(',')
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect();
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("标题包含 (逗号分隔):");
                        if ui.text_edit_singleline(&mut titles).changed() {
                            st.config.profiles[p_idx].match_title_contains = titles
                                .split(',')
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect();
                        }
                    });
                });
                ui.add_space(4.0);
            }

            // Button Editor Card
            let btn = self.selected_button;
            let mut sync_button_to_all = false;
            ui.horizontal_wrapped(|ui| {
                ui.heading(format!("编辑按键：{}", btn.display_name()));
                if ui.button("📋 同步此按键到所有方案").clicked() {
                    sync_button_to_all = true;
                }
            });
            if p_idx == 0 && st.config.auto_switch_profile {
                ui.colored_label(
                    egui::Color32::from_rgb(245, 195, 95),
                    "提示：当前已开启「按前台窗口自动切换方案」。在 Antigravity / ChatGPT 窗口中会使用各自专属方案；若希望改动同时生效，请点击上方「同步此按键到所有方案」或直接切换到对应方案标签修改。",
                );
            }
            ui.add_space(6.0);

            let mut binding = st.config.profiles[p_idx].binding_for(btn);

            egui::ScrollArea::vertical().show(ui, |ui| {
                egui::Frame::group(ui.style())
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.strong("按下 / 短按触发动作");
                        ui.add_space(4.0);
                        action_editor(ui, "press", &mut binding.on_press);
                    });

                ui.add_space(8.0);

                egui::Frame::group(ui.style())
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.strong("松开触发动作（可选，适合按住说话 Push-to-Talk）");
                        ui.label(
                            egui::RichText::new(
                                "例如：按下设为「系统语音输入 (Win+H)」，松开也设为「系统语音输入 (Win+H)」，即可按住说话、松手结束。",
                            )
                            .weak()
                            .size(12.0),
                        );
                        ui.add_space(4.0);
                        action_editor(ui, "release", &mut binding.on_release);
                    });

                ui.add_space(8.0);

                egui::Frame::group(ui.style())
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.strong("长按触发动作（可选）");
                        ui.label(
                            egui::RichText::new(
                                "若设置了长按动作，短按会在松手时触发，按住超过长按阈值则触发长按动作。",
                            )
                            .weak()
                            .size(12.0),
                        );
                        ui.add_space(4.0);
                        action_editor(ui, "long_press", &mut binding.on_long_press);
                    });

                ui.add_space(8.0);

                ui.add_enabled_ui(binding.on_long_press.is_none(), |ui| {
                    ui.checkbox(
                        &mut binding.repeat_on_hold,
                        "按住连发（仅在未设置长按动作时生效，适合方向键或连续退格）",
                    );
                });

                if sync_button_to_all {
                    for profile in &mut st.config.profiles {
                        profile.bindings.insert(btn, binding.clone());
                    }
                    self.status_toast = Some(format!(
                        "已将 {} 的配置同步到全部 {} 个方案（请点击保存）",
                        btn.short_label(),
                        st.config.profiles.len()
                    ));
                } else {
                    st.config.profiles[p_idx].bindings.insert(btn, binding);
                }

                ui.add_space(12.0);
                ui.separator();
                ui.collapsing("高级手感参数（长按阈值 / 连发速度 / 摇杆死区）", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("长按判定 (ms):");
                        ui.add(egui::Slider::new(&mut st.config.long_press_ms, 200..=1000));
                    });
                    ui.horizontal(|ui| {
                        ui.label("连发起始延迟 (ms):");
                        ui.add(egui::Slider::new(&mut st.config.repeat_delay_ms, 150..=800));
                    });
                    ui.horizontal(|ui| {
                        ui.label("连发间隔 (ms):");
                        ui.add(egui::Slider::new(&mut st.config.repeat_interval_ms, 35..=250));
                    });
                    ui.horizontal(|ui| {
                        ui.label("摇杆死区:");
                        ui.add(egui::Slider::new(&mut st.config.stick_deadzone, 0.1..=0.6));
                    });
                });
            });
        });
    }
}

fn action_editor(ui: &mut egui::Ui, id_salt: &str, action: &mut Action) {
    let mut mode = match action {
        Action::None => 0,
        Action::Preset(_) => 1,
        Action::Shortcut { .. } => 2,
        Action::TypeText(_) => 3,
    };

    ui.horizontal(|ui| {
        ui.radio_value(&mut mode, 0, "无动作");
        ui.radio_value(&mut mode, 1, "AI / 编辑预设");
        ui.radio_value(&mut mode, 2, "自定义快捷键");
        ui.radio_value(&mut mode, 3, "输入文本 / Prompt");
    });

    match mode {
        0 => *action = Action::None,
        1 => {
            if !matches!(action, Action::Preset(_)) {
                *action = Action::Preset(PresetAction::DeleteWord);
            }
            if let Action::Preset(preset) = action {
                egui::ComboBox::from_id_salt(format!("{id_salt}_preset"))
                    .width(340.0)
                    .selected_text(preset.label())
                    .show_ui(ui, |ui| {
                        for &p in &PresetAction::ALL {
                            ui.selectable_value(preset, p, p.label());
                        }
                    });
            }
        }
        2 => {
            if !matches!(action, Action::Shortcut { .. }) {
                *action = Action::Shortcut {
                    modifiers: vec![Modifier::Ctrl],
                    key: KeyCode::Backspace,
                };
            }
            if let Action::Shortcut { modifiers, key } = action {
                ui.horizontal(|ui| {
                    for m in [Modifier::Ctrl, Modifier::Alt, Modifier::Shift, Modifier::Win] {
                        let mut has = modifiers.contains(&m);
                        if ui.checkbox(&mut has, m.label()).changed() {
                            if has && !modifiers.contains(&m) {
                                modifiers.push(m);
                            } else if !has {
                                modifiers.retain(|x| *x != m);
                            }
                        }
                    }
                    egui::ComboBox::from_id_salt(format!("{id_salt}_key"))
                        .width(120.0)
                        .selected_text(key.label())
                        .show_ui(ui, |ui| {
                            for &k in &KeyCode::ALL {
                                ui.selectable_value(key, k, k.label());
                            }
                        });
                });
            }
        }
        3 => {
            if !matches!(action, Action::TypeText(_)) {
                *action = Action::TypeText("请帮我精简一下上面的内容".to_string());
            }
            if let Action::TypeText(text) = action {
                ui.add(
                    egui::TextEdit::singleline(text)
                        .desired_width(380.0)
                        .hint_text("输入要一键发送的文本或常用 Prompt..."),
                );
            }
        }
        _ => {}
    }
}

fn draw_gamepad_diagram(
    ui: &mut egui::Ui,
    pressed: &HashSet<PadButton>,
    selected: &mut PadButton,
) {
    let desired = egui::vec2(350.0, 215.0);
    let (rect, response) = ui.allocate_exact_size(desired, egui::Sense::click());
    let painter = ui.painter_at(rect);

    // Controller body backdrop
    painter.rect_filled(
        rect,
        egui::CornerRadius::same(16),
        egui::Color32::from_rgb(32, 35, 42),
    );
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(16),
        egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(65, 72, 86)),
        egui::StrokeKind::Inside,
    );

    let o = rect.min;
    let buttons: &[(PadButton, egui::Pos2, egui::Vec2)] = &[
        // Triggers & Bumpers
        (PadButton::LeftTrigger, o + egui::vec2(48.0, 22.0), egui::vec2(52.0, 22.0)),
        (PadButton::LeftBumper, o + egui::vec2(48.0, 48.0), egui::vec2(56.0, 20.0)),
        (PadButton::RightTrigger, o + egui::vec2(302.0, 22.0), egui::vec2(52.0, 22.0)),
        (PadButton::RightBumper, o + egui::vec2(302.0, 48.0), egui::vec2(56.0, 20.0)),
        // Center View/Menu
        (PadButton::Select, o + egui::vec2(142.0, 92.0), egui::vec2(42.0, 22.0)),
        (PadButton::Start, o + egui::vec2(208.0, 92.0), egui::vec2(42.0, 22.0)),
        // Sticks (L3 / R3)
        (PadButton::LeftStick, o + egui::vec2(72.0, 98.0), egui::vec2(40.0, 40.0)),
        (PadButton::RightStick, o + egui::vec2(236.0, 154.0), egui::vec2(40.0, 40.0)),
        // D-Pad
        (PadButton::DPadUp, o + egui::vec2(114.0, 134.0), egui::vec2(26.0, 24.0)),
        (PadButton::DPadDown, o + egui::vec2(114.0, 178.0), egui::vec2(26.0, 24.0)),
        (PadButton::DPadLeft, o + egui::vec2(88.0, 156.0), egui::vec2(26.0, 24.0)),
        (PadButton::DPadRight, o + egui::vec2(140.0, 156.0), egui::vec2(26.0, 24.0)),
        // Face Buttons (Xbox / Beitong layout)
        (PadButton::North, o + egui::vec2(282.0, 74.0), egui::vec2(30.0, 30.0)),
        (PadButton::West, o + egui::vec2(252.0, 102.0), egui::vec2(30.0, 30.0)),
        (PadButton::East, o + egui::vec2(312.0, 102.0), egui::vec2(30.0, 30.0)),
        (PadButton::South, o + egui::vec2(282.0, 130.0), egui::vec2(30.0, 30.0)),
    ];

    let click_pos = if response.clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };

    for &(btn, center, size) in buttons {
        let btn_rect = egui::Rect::from_center_size(center, size);
        if let Some(pos) = click_pos
            && btn_rect.contains(pos)
        {
            *selected = btn;
        }

        let is_down = pressed.contains(&btn);
        let is_sel = *selected == btn;

        let fill = if is_down {
            egui::Color32::from_rgb(56, 195, 120)
        } else if is_sel {
            egui::Color32::from_rgb(55, 115, 210)
        } else {
            egui::Color32::from_rgb(52, 57, 68)
        };
        let stroke_color = if is_sel {
            egui::Color32::from_rgb(160, 210, 255)
        } else {
            egui::Color32::from_rgb(90, 98, 115)
        };

        let rounding = if size.x == size.y {
            egui::CornerRadius::same((size.x / 2.0) as u8)
        } else {
            egui::CornerRadius::same(6)
        };

        painter.rect_filled(btn_rect, rounding, fill);
        painter.rect_stroke(
            btn_rect,
            rounding,
            egui::Stroke::new(if is_sel { 2.0_f32 } else { 1.0_f32 }, stroke_color),
            egui::StrokeKind::Inside,
        );
        painter.text(
            center,
            egui::Align2::CENTER_CENTER,
            btn.short_label(),
            egui::FontId::proportional(12.0),
            egui::Color32::WHITE,
        );
    }
}
