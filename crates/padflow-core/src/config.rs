use crate::model::{Action, AppConfig, ButtonBinding, PadButton, PresetAction, Profile};
use anyhow::{Context, Result};
use directories::ProjectDirs;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

pub fn config_file_path() -> PathBuf {
    if let Some(dirs) = ProjectDirs::from("dev", "PadFlow", "PadFlow") {
        return dirs.config_dir().join("config.toml");
    }
    PathBuf::from("padflow_config.toml")
}

fn binding(on_press: Action, on_release: Action, on_long_press: Action, repeat_on_hold: bool) -> ButtonBinding {
    ButtonBinding {
        on_press,
        on_release,
        on_long_press,
        repeat_on_hold,
    }
}

fn base_bindings() -> BTreeMap<PadButton, ButtonBinding> {
    let mut b = BTreeMap::new();
    b.insert(
        PadButton::South,
        binding(Action::Preset(PresetAction::SendEnter), Action::None, Action::None, false),
    );
    b.insert(
        PadButton::East,
        binding(
            Action::Preset(PresetAction::CancelOrStop),
            Action::None,
            Action::Preset(PresetAction::Undo),
            false,
        ),
    );
    b.insert(
        PadButton::West,
        binding(
            Action::Preset(PresetAction::DeleteWord),
            Action::None,
            Action::Preset(PresetAction::ClearInput),
            false,
        ),
    );
    b.insert(
        PadButton::North,
        binding(
            Action::Preset(PresetAction::VoiceWinDictation),
            Action::None,
            Action::Preset(PresetAction::ChatGptSummon),
            false,
        ),
    );
    b.insert(
        PadButton::LeftBumper,
        binding(Action::None, Action::None, Action::None, false),
    );
    b.insert(
        PadButton::RightBumper,
        binding(Action::Preset(PresetAction::SwitchWindow), Action::None, Action::None, false),
    );
    b.insert(
        PadButton::LeftTrigger,
        binding(Action::Preset(PresetAction::DeleteWord), Action::None, Action::None, true),
    );
    // Default RightTrigger: Push-to-Talk using the app's built-in dictation microphone button
    // (ChatGPT "听写" / Antigravity "Record voice memo") via Windows UI Automation.
    b.insert(
        PadButton::RightTrigger,
        binding(
            Action::Preset(PresetAction::AppDictationToggle),
            Action::Preset(PresetAction::AppDictationToggle),
            Action::None,
            false,
        ),
    );
    b.insert(
        PadButton::LeftStick,
        binding(
            Action::Preset(PresetAction::SidebarOpenSelected),
            Action::None,
            Action::None,
            false,
        ),
    );
    b.insert(
        PadButton::RightStick,
        binding(
            Action::Preset(PresetAction::DeleteWord),
            Action::None,
            Action::Preset(PresetAction::DeleteLine),
            false,
        ),
    );
    b.insert(
        PadButton::DPadUp,
        binding(Action::Preset(PresetAction::CursorUp), Action::None, Action::None, true),
    );
    b.insert(
        PadButton::DPadDown,
        binding(Action::Preset(PresetAction::CursorDown), Action::None, Action::None, true),
    );
    b.insert(
        PadButton::DPadLeft,
        binding(Action::Preset(PresetAction::CursorLeft), Action::None, Action::None, true),
    );
    b.insert(
        PadButton::DPadRight,
        binding(Action::Preset(PresetAction::CursorRight), Action::None, Action::None, true),
    );
    b.insert(
        PadButton::Select,
        binding(Action::Preset(PresetAction::ChatGptSummon), Action::None, Action::None, false),
    );
    b.insert(
        PadButton::Start,
        binding(
            Action::Preset(PresetAction::Paste),
            Action::None,
            Action::Preset(PresetAction::Copy),
            false,
        ),
    );
    b
}

pub fn default_config() -> AppConfig {
    let default_profile = Profile {
        id: "default".to_string(),
        name: "全局默认".to_string(),
        match_processes: vec![],
        match_title_contains: vec![],
        bindings: base_bindings(),
    };

    let mut ag_bindings = base_bindings();
    ag_bindings.insert(
        PadButton::Start,
        binding(
            Action::Preset(PresetAction::AntigravityNewChat),
            Action::None,
            Action::Preset(PresetAction::ClearInput),
            false,
        ),
    );
    let antigravity_profile = Profile {
        id: "antigravity".to_string(),
        name: "Antigravity (反重力)".to_string(),
        match_processes: vec!["antigravity.exe".to_string(), "Antigravity".to_string()],
        match_title_contains: vec!["Antigravity".to_string()],
        bindings: ag_bindings,
    };

    let mut gpt_bindings = base_bindings();
    gpt_bindings.insert(
        PadButton::LeftBumper,
        binding(
            Action::Preset(PresetAction::ChatGptToggleMode),
            Action::None,
            Action::None,
            false,
        ),
    );
    gpt_bindings.insert(
        PadButton::North,
        binding(
            Action::Preset(PresetAction::ChatGptDictation),
            Action::None,
            Action::Preset(PresetAction::ChatGptNewChat),
            false,
        ),
    );
    gpt_bindings.insert(
        PadButton::Start,
        binding(
            Action::Preset(PresetAction::ChatGptNewChat),
            Action::None,
            Action::Preset(PresetAction::ChatGptFocusInput),
            false,
        ),
    );
    let chatgpt_profile = Profile {
        id: "chatgpt".to_string(),
        name: "ChatGPT 桌面版".to_string(),
        match_processes: vec!["chatgpt.exe".to_string(), "ChatGPT".to_string()],
        match_title_contains: vec!["ChatGPT".to_string()],
        bindings: gpt_bindings,
    };

    AppConfig {
        enabled: true,
        auto_switch_profile: true,
        stick_scroll_enabled: true,
        left_stick_sidebar_enabled: true,
        stick_deadzone: 0.28,
        long_press_ms: 420,
        repeat_delay_ms: 350,
        repeat_interval_ms: 85,
        profiles: vec![default_profile, antigravity_profile, chatgpt_profile],
    }
}

pub fn load_or_create_config() -> Result<AppConfig> {
    let path = config_file_path();
    if path.exists() {
        let content = fs::read_to_string(&path)
            .with_context(|| format!("读取配置文件失败: {}", path.display()))?;
        let mut cfg: AppConfig = toml::from_str(&content)
            .with_context(|| format!("解析配置文件失败: {}", path.display()))?;
        if cfg.profiles.is_empty() {
            cfg.profiles = default_config().profiles;
        }
        return Ok(cfg);
    }

    let cfg = default_config();
    let _ = save_config(&cfg);
    Ok(cfg)
}

pub fn save_config(cfg: &AppConfig) -> Result<()> {
    let path = config_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let toml_str = toml::to_string_pretty(cfg)?;
    fs::write(&path, toml_str)
        .with_context(|| format!("写入配置文件失败: {}", path.display()))?;
    Ok(())
}
