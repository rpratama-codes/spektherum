use std::path::PathBuf;

use iced::Size;
use iced::keyboard::{Key, Modifiers};

use crate::config::Preferences;
use crate::core::pipeline::PipelineEvent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveModal {
    None,
    Preferences,
    About,
}

#[derive(Debug, Clone)]
pub enum Message {
    OpenFileDialog,
    FileSelected(Option<PathBuf>),
    SaveFileDialog,
    SavePathSelected(Option<PathBuf>),
    OpenPreferences,
    OpenAbout,
    CloseModal,
    OpenHelp,
    OpenWebsite,
    Quit,

    // Preferences toggles
    ToggleHideFullPath(bool),
    ToggleShowDetailedDesc(bool),

    // Analysis parameter controls
    NextChannel,
    PrevChannel,
    NextStream,
    PrevStream,
    NextWindowFn,
    PrevWindowFn,
    NextPalette,
    PrevPalette,
    IncFftBits,
    DecFftBits,
    IncUpperRange,
    DecUpperRange,
    IncLowerRange,
    DecLowerRange,

    // Runtime & pipeline events
    WindowResized(Size),
    ResizeDebounceTick(u64),
    FileDropped(PathBuf),
    KeyPressed {
        key: Key,
        modified_key: Key,
        modifiers: Modifiers,
    },
    PipelineUpdate(u64, PipelineEvent),
}

pub struct LaunchConfig {
    pub initial_file: Option<PathBuf>,
    pub width: u32,
    pub height: u32,
    pub preferences: Preferences,
}
