pub mod foreground;
pub mod injector;
pub mod overlay;
pub mod uia;

pub use foreground::{ForegroundWindowInfo, get_foreground_window_info};
pub use injector::{InputInjector, SendInputInjector};
pub use overlay::{HighlightRect, hide_highlight, show_highlight};
pub use uia::{
    invoke_app_dictation_button, sidebar_move_focus, sidebar_open_focused, toggle_chatgpt_mode,
};
