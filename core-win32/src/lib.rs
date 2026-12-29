//! Integração com o desktop do Windows compartilhada pelo daemon e pela UI.

pub mod config;
pub mod desktop;
pub mod fullscreen;
pub mod ipc;
pub mod taskbar;

pub use config::{Config, Fit, TaskbarStyle};
pub use desktop::{DesktopLayer, find_workerw};
pub use fullscreen::is_fullscreen_active;
pub use taskbar::set_taskbar_style;
