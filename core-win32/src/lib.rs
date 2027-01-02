//! Integração com o desktop do Windows compartilhada pelo daemon e pela UI.

pub mod config;
pub mod desktop;
pub mod formula;
pub mod fullscreen;
pub mod icon;
pub mod ipc;
pub mod skin;
pub mod skin_library;
pub mod taskbar;
pub mod thumbnail;

pub use config::{
    Config, Fit, Look, MonitorWallpaper, Placement, SkinSettings, Spread, TaskbarStyle,
};
pub use desktop::{DesktopLayer, find_workerw};
pub use fullscreen::is_fullscreen_active;
pub use taskbar::set_taskbar_style;
