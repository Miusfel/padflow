use crate::model::{Action, AppConfig, PadButton, Profile};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerKind {
    Press,
    ShortRelease,
    Release,
    LongPress,
    Repeat,
}

impl TriggerKind {
    pub fn label(self) -> &'static str {
        match self {
            TriggerKind::Press => "按下",
            TriggerKind::ShortRelease => "短按",
            TriggerKind::Release => "松开",
            TriggerKind::LongPress => "长按",
            TriggerKind::Repeat => "连发",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TriggeredAction {
    pub button: PadButton,
    pub action: Action,
    pub kind: TriggerKind,
}

#[derive(Debug, Clone)]
struct HeldState {
    pressed_at: Instant,
    long_fired: bool,
    last_repeat_at: Option<Instant>,
}

#[derive(Debug, Default)]
pub struct ButtonStateMachine {
    held: HashMap<PadButton, HeldState>,
}

impl ButtonStateMachine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_pressed(&self, btn: PadButton) -> bool {
        self.held.contains_key(&btn)
    }

    pub fn on_button_down(
        &mut self,
        btn: PadButton,
        profile: &Profile,
        now: Instant,
    ) -> Option<TriggeredAction> {
        if self.held.contains_key(&btn) {
            return None;
        }
        let binding = profile.binding_for(btn);
        self.held.insert(
            btn,
            HeldState {
                pressed_at: now,
                long_fired: false,
                last_repeat_at: None,
            },
        );

        // If no long-press action is configured, trigger press immediately for snappy feel.
        if binding.on_long_press.is_none() && !binding.on_press.is_none() {
            return Some(TriggeredAction {
                button: btn,
                action: binding.on_press,
                kind: TriggerKind::Press,
            });
        }
        None
    }

    pub fn on_button_up(
        &mut self,
        btn: PadButton,
        profile: &Profile,
    ) -> Option<TriggeredAction> {
        let state = self.held.remove(&btn)?;
        let binding = profile.binding_for(btn);

        // When a long-press action exists, short press fires on release if long press didn't fire.
        if !binding.on_long_press.is_none() {
            if !state.long_fired && !binding.on_press.is_none() {
                return Some(TriggeredAction {
                    button: btn,
                    action: binding.on_press,
                    kind: TriggerKind::ShortRelease,
                });
            }
            if state.long_fired && !binding.on_release.is_none() {
                return Some(TriggeredAction {
                    button: btn,
                    action: binding.on_release,
                    kind: TriggerKind::Release,
                });
            }
            return None;
        }

        // No long-press configured: press already fired on down; fire on_release on up (Push-to-Talk).
        if !binding.on_release.is_none() {
            return Some(TriggeredAction {
                button: btn,
                action: binding.on_release,
                kind: TriggerKind::Release,
            });
        }
        None
    }

    pub fn tick(
        &mut self,
        profile: &Profile,
        cfg: &AppConfig,
        now: Instant,
    ) -> Vec<TriggeredAction> {
        let mut out = Vec::new();
        let long_dur = Duration::from_millis(cfg.long_press_ms.max(150));
        let repeat_delay = Duration::from_millis(cfg.repeat_delay_ms.max(100));
        let repeat_interval = Duration::from_millis(cfg.repeat_interval_ms.max(30));

        for (&btn, state) in self.held.iter_mut() {
            let binding = profile.binding_for(btn);
            let elapsed = now.saturating_duration_since(state.pressed_at);

            if !binding.on_long_press.is_none() && !state.long_fired && elapsed >= long_dur {
                state.long_fired = true;
                out.push(TriggeredAction {
                    button: btn,
                    action: binding.on_long_press,
                    kind: TriggerKind::LongPress,
                });
                continue;
            }

            if binding.on_long_press.is_none()
                && binding.repeat_on_hold
                && !binding.on_press.is_none()
                && elapsed >= repeat_delay
            {
                let should_fire = match state.last_repeat_at {
                    None => true,
                    Some(last) => now.saturating_duration_since(last) >= repeat_interval,
                };
                if should_fire {
                    state.last_repeat_at = Some(now);
                    out.push(TriggeredAction {
                        button: btn,
                        action: binding.on_press,
                        kind: TriggerKind::Repeat,
                    });
                }
            }
        }

        out
    }

    pub fn clear(&mut self) {
        self.held.clear();
    }
}
