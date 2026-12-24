use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PadButton {
    South,        // A
    East,         // B
    West,         // X
    North,        // Y
    LeftBumper,   // LB
    RightBumper,  // RB
    LeftTrigger,  // LT
    RightTrigger, // RT
    Select,       // View / Back
    Start,        // Menu
    LeftStick,    // L3 (可映射北通背键 M1)
    RightStick,   // R3 (可映射北通背键 M2)
    DPadUp,
    DPadDown,
    DPadLeft,
    DPadRight,
}

impl PadButton {
    pub const ALL: [PadButton; 16] = [
        PadButton::South,
        PadButton::East,
        PadButton::West,
        PadButton::North,
        PadButton::LeftBumper,
        PadButton::RightBumper,
        PadButton::LeftTrigger,
        PadButton::RightTrigger,
        PadButton::Select,
        PadButton::Start,
        PadButton::LeftStick,
        PadButton::RightStick,
        PadButton::DPadUp,
        PadButton::DPadDown,
        PadButton::DPadLeft,
        PadButton::DPadRight,
    ];

    pub fn short_label(self) -> &'static str {
        match self {
            PadButton::South => "A",
            PadButton::East => "B",
            PadButton::West => "X",
            PadButton::North => "Y",
            PadButton::LeftBumper => "LB",
            PadButton::RightBumper => "RB",
            PadButton::LeftTrigger => "LT",
            PadButton::RightTrigger => "RT",
            PadButton::Select => "View",
            PadButton::Start => "Menu",
            PadButton::LeftStick => "L3",
            PadButton::RightStick => "R3",
            PadButton::DPadUp => "↑",
            PadButton::DPadDown => "↓",
            PadButton::DPadLeft => "←",
            PadButton::DPadRight => "→",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            PadButton::South => "A 键 (South)",
            PadButton::East => "B 键 (East)",
            PadButton::West => "X 键 (West)",
            PadButton::North => "Y 键 (North)",
            PadButton::LeftBumper => "左肩键 LB",
            PadButton::RightBumper => "右肩键 RB",
            PadButton::LeftTrigger => "左扳机 LT",
            PadButton::RightTrigger => "右扳机 RT",
            PadButton::Select => "视图键 View",
            PadButton::Start => "菜单键 Menu",
            PadButton::LeftStick => "左摇杆下压 L3 (可绑背键M1)",
            PadButton::RightStick => "右摇杆下压 R3 (可绑背键M2)",
            PadButton::DPadUp => "十字键 上",
            PadButton::DPadDown => "十字键 下",
            PadButton::DPadLeft => "十字键 左",
            PadButton::DPadRight => "十字键 右",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Win,
}

impl Modifier {
    pub fn label(self) -> &'static str {
        match self {
            Modifier::Ctrl => "Ctrl",
            Modifier::Alt => "Alt",
            Modifier::Shift => "Shift",
            Modifier::Win => "Win",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KeyCode {
    Enter,
    Escape,
    Backspace,
    Delete,
    Tab,
    Space,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
}

impl KeyCode {
    pub const ALL: [KeyCode; 40] = [
        KeyCode::Enter,
        KeyCode::Escape,
        KeyCode::Backspace,
        KeyCode::Delete,
        KeyCode::Tab,
        KeyCode::Space,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::PageUp,
        KeyCode::PageDown,
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::A,
        KeyCode::B,
        KeyCode::C,
        KeyCode::D,
        KeyCode::E,
        KeyCode::F,
        KeyCode::G,
        KeyCode::H,
        KeyCode::I,
        KeyCode::J,
        KeyCode::K,
        KeyCode::L,
        KeyCode::M,
        KeyCode::N,
        KeyCode::O,
        KeyCode::P,
        KeyCode::Q,
        KeyCode::R,
        KeyCode::S,
        KeyCode::T,
        KeyCode::U,
        KeyCode::V,
        KeyCode::W,
        KeyCode::X,
        KeyCode::Y,
        KeyCode::Z,
    ];

    pub fn label(self) -> &'static str {
        match self {
            KeyCode::Enter => "Enter",
            KeyCode::Escape => "Esc",
            KeyCode::Backspace => "Backspace",
            KeyCode::Delete => "Delete",
            KeyCode::Tab => "Tab",
            KeyCode::Space => "Space",
            KeyCode::Home => "Home",
            KeyCode::End => "End",
            KeyCode::PageUp => "PageUp",
            KeyCode::PageDown => "PageDown",
            KeyCode::Up => "↑",
            KeyCode::Down => "↓",
            KeyCode::Left => "←",
            KeyCode::Right => "→",
            KeyCode::A => "A",
            KeyCode::B => "B",
            KeyCode::C => "C",
            KeyCode::D => "D",
            KeyCode::E => "E",
            KeyCode::F => "F",
            KeyCode::G => "G",
            KeyCode::H => "H",
            KeyCode::I => "I",
            KeyCode::J => "J",
            KeyCode::K => "K",
            KeyCode::L => "L",
            KeyCode::M => "M",
            KeyCode::N => "N",
            KeyCode::O => "O",
            KeyCode::P => "P",
            KeyCode::Q => "Q",
            KeyCode::R => "R",
            KeyCode::S => "S",
            KeyCode::T => "T",
            KeyCode::U => "U",
            KeyCode::V => "V",
            KeyCode::W => "W",
            KeyCode::X => "X",
            KeyCode::Y => "Y",
            KeyCode::Z => "Z",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PresetAction {
    SendEnter,
    DeleteWord,
    DeleteChar,
    DeleteLine,
    ClearInput,
    Undo,
    CancelOrStop,
    AppDictationToggle,
    VoiceWinDictation,
    ChatGptSummon,
    ChatGptNewChat,
    ChatGptDictation,
    ChatGptFocusInput,
    ChatGptToggleMode,
    AntigravityNewChat,
    SwitchWindow,
    Copy,
    Paste,
    ScrollUp,
    ScrollDown,
    CursorUp,
    CursorDown,
    CursorLeft,
    CursorRight,
    SelectWordLeft,
    SidebarPrev,
    SidebarNext,
    SidebarOpenSelected,
}

impl PresetAction {
    pub const ALL: [PresetAction; 28] = [
        PresetAction::SendEnter,
        PresetAction::DeleteWord,
        PresetAction::DeleteChar,
        PresetAction::DeleteLine,
        PresetAction::ClearInput,
        PresetAction::Undo,
        PresetAction::CancelOrStop,
        PresetAction::AppDictationToggle,
        PresetAction::VoiceWinDictation,
        PresetAction::ChatGptSummon,
        PresetAction::ChatGptNewChat,
        PresetAction::ChatGptDictation,
        PresetAction::ChatGptFocusInput,
        PresetAction::ChatGptToggleMode,
        PresetAction::AntigravityNewChat,
        PresetAction::SwitchWindow,
        PresetAction::Copy,
        PresetAction::Paste,
        PresetAction::ScrollUp,
        PresetAction::ScrollDown,
        PresetAction::CursorUp,
        PresetAction::CursorDown,
        PresetAction::CursorLeft,
        PresetAction::CursorRight,
        PresetAction::SelectWordLeft,
        PresetAction::SidebarPrev,
        PresetAction::SidebarNext,
        PresetAction::SidebarOpenSelected,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PresetAction::SendEnter => "发送 / 确认 (Enter)",
            PresetAction::DeleteWord => "按词删除 (Ctrl+Backspace)",
            PresetAction::DeleteChar => "单字退格 (Backspace)",
            PresetAction::DeleteLine => "删除整行 (Shift+Home → Backspace)",
            PresetAction::ClearInput => "清空输入框 (Ctrl+A → Backspace)",
            PresetAction::Undo => "撤销 (Ctrl+Z)",
            PresetAction::CancelOrStop => "取消 / 停止生成 (Esc)",
            PresetAction::AppDictationToggle => "应用自带听写 (自动点反重力/ChatGPT麦克风)",
            PresetAction::VoiceWinDictation => "系统语音输入 (Win+H)",
            PresetAction::ChatGptSummon => "全局呼出 ChatGPT (Alt+Space)",
            PresetAction::ChatGptNewChat => "ChatGPT 新建对话 (Ctrl+Shift+O)",
            PresetAction::ChatGptDictation => "ChatGPT 语音听写 (Ctrl+Shift+D)",
            PresetAction::ChatGptFocusInput => "ChatGPT 聚焦输入框 (Shift+Esc)",
            PresetAction::ChatGptToggleMode => "ChatGPT 切换模式 (ChatGPT ↔ Codex)",
            PresetAction::AntigravityNewChat => "反重力新建对话 (Ctrl+N)",
            PresetAction::SwitchWindow => "切换窗口 (Alt+Tab)",
            PresetAction::Copy => "复制 (Ctrl+C)",
            PresetAction::Paste => "粘贴 (Ctrl+V)",
            PresetAction::ScrollUp => "向上滚动",
            PresetAction::ScrollDown => "向下滚动",
            PresetAction::CursorUp => "光标上移 (↑)",
            PresetAction::CursorDown => "光标下移 (↓)",
            PresetAction::CursorLeft => "光标左移 (←)",
            PresetAction::CursorRight => "光标右移 (→)",
            PresetAction::SelectWordLeft => "向左选词 (Ctrl+Shift+←)",
            PresetAction::SidebarPrev => "左侧对话列表：上一项",
            PresetAction::SidebarNext => "左侧对话列表：下一项",
            PresetAction::SidebarOpenSelected => "进入当前预选对话 (左摇杆按下)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "type", content = "value")]
pub enum Action {
    #[default]
    None,
    Preset(PresetAction),
    Shortcut {
        modifiers: Vec<Modifier>,
        key: KeyCode,
    },
    TypeText(String),
}

impl Action {
    pub fn is_none(&self) -> bool {
        matches!(self, Action::None)
    }

    pub fn summary(&self) -> String {
        match self {
            Action::None => "无动作".to_string(),
            Action::Preset(p) => p.label().to_string(),
            Action::Shortcut { modifiers, key } => {
                let mut parts: Vec<&str> = modifiers.iter().map(|m| m.label()).collect();
                parts.push(key.label());
                format!("快捷键 {}", parts.join("+"))
            }
            Action::TypeText(text) => format!("输入文本: {}", text),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ButtonBinding {
    pub on_press: Action,
    #[serde(default)]
    pub on_release: Action,
    #[serde(default)]
    pub on_long_press: Action,
    #[serde(default)]
    pub repeat_on_hold: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub match_processes: Vec<String>,
    #[serde(default)]
    pub match_title_contains: Vec<String>,
    #[serde(default)]
    pub bindings: BTreeMap<PadButton, ButtonBinding>,
}

impl Profile {
    pub fn matches(&self, process_name: &str, window_title: &str) -> bool {
        let proc_lower = process_name.to_lowercase();
        let title_lower = window_title.to_lowercase();
        let proc_hit = self
            .match_processes
            .iter()
            .any(|p| !p.is_empty() && proc_lower.contains(&p.to_lowercase()));
        let title_hit = self
            .match_title_contains
            .iter()
            .any(|t| !t.is_empty() && title_lower.contains(&t.to_lowercase()));
        proc_hit || title_hit
    }

    pub fn binding_for(&self, btn: PadButton) -> ButtonBinding {
        self.bindings.get(&btn).cloned().unwrap_or_default()
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppConfig {
    pub enabled: bool,
    pub auto_switch_profile: bool,
    pub stick_scroll_enabled: bool,
    #[serde(default = "default_true")]
    pub left_stick_sidebar_enabled: bool,
    pub stick_deadzone: f32,
    pub long_press_ms: u64,
    pub repeat_delay_ms: u64,
    pub repeat_interval_ms: u64,
    pub profiles: Vec<Profile>,
}

impl AppConfig {
    pub fn resolve_profile_index(&self, process_name: &str, window_title: &str) -> usize {
        for (idx, profile) in self.profiles.iter().enumerate() {
            if idx == 0 {
                continue;
            }
            if profile.matches(process_name, window_title) {
                return idx;
            }
        }
        0
    }
}
