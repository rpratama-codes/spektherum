pub mod cli;
pub mod config;
pub mod core;
pub mod render;
pub mod ui;

pub const PACKAGE_NAME: &str = "Spektherum";
pub const PACKAGE_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const ICON_PNG: &[u8] = include_bytes!("../data/icons/128x128/spektherum.png");
