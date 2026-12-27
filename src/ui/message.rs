use std::path::PathBuf;

use iced::keyboard::{Key, Modifiers};
use iced::{Size, window};

use crate::config::Preferences;
use crate::core::audio::AudioInfo;
use crate::core::palette::Palette;
use crate::core::pipeline::{PipelineEvent, WindowFunction};
use crate::render::ExportImageFormat;
use crate::ui::context_menu::TextContextTarget;
use crate::ui::text_editing::{EditableField, TextCursorSnapshot};
#[cfg(target_os = "linux")]
use crate::ui::wayland_dnd::WaylandDndEvent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveDialog {
    None,
    Preferences,
    About,
    ConfirmSaveMetadata,
    SaveSpectrogram,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveMenu {
    None,
    File,
    View,
    Analysis,
    Help,
}

#[derive(Debug, Clone)]
pub enum Message {
    // Menu bar state
    ToggleMenu(ActiveMenu),
    HoverMenu(ActiveMenu),
    CloseMenu,

    // Application actions
    OpenFileDialog,
    CanvasDoubleClicked,
    FileSelected(Option<PathBuf>),
    SaveFileDialog,
    OpenPreferences,
    OpenAbout,
    CloseDialog,
    OpenHelp,
    OpenWebsite,
    Quit,

    // Preferences & view toggles
    ToggleHideFullPath(bool),
    ToggleShowDetailedDesc(bool),
    PrefExportDirChanged(String),
    PrefBrowseExportDir,
    PrefExportDirSelected(Option<PathBuf>),
    PrefResetExportDir,
    PrefExportNameTemplateChanged(String),
    PrefExportFormatChanged(ExportImageFormat),
    ToggleFileInfoPanel,

    // Save spectrogram modal
    ExportFormatChanged(ExportImageFormat),
    ExportResolutionPreset(u32, u32),
    ExportResolutionCustom,
    ExportWidthChanged(String),
    ExportHeightChanged(String),
    ExportDirectoryChanged(String),
    ExportBrowseDirectory,
    ExportDirectorySelected(Option<PathBuf>),
    ExportFilenameChanged(String),
    ConfirmExportImage,
    ExportImageFinished(Result<PathBuf, String>),

    // Info panel resize splitter
    StartSplitterDrag,
    SplitterMoved(f32),
    EndSplitterDrag,
    SplitterHovered(bool),
    ResetInfoPanelHeight,

    // Metadata editing & saving
    MetadataTagKeyChanged(usize, String),
    MetadataTagValueChanged(usize, String),
    AddMetadataTag,
    AddCommonMetadataTags,
    RemoveMetadataTag(usize),
    RevertMetadataEdits,
    RequestSaveMetadata,
    ConfirmSaveMetadata,
    MetadataSaved(Result<Box<AudioInfo>, String>),

    // Right-click text context menu, undo/redo & clipboard operations
    OpenTextContextMenu(TextContextTarget),
    CloseContextMenu,
    CopyToClipboard(String),
    CopyAllFileInfo,
    ContextUndo(EditableField),
    ContextRedo(EditableField),
    UndoRedoActiveField {
        redo: bool,
    },
    ContextCopy(EditableField),
    ContextCut(EditableField),
    ContextRequestPaste(EditableField),
    ContextPasteLoaded {
        field: EditableField,
        cursor: TextCursorSnapshot,
        contents: Option<String>,
    },
    ContextClear(EditableField),
    ContextSelectAll(EditableField),

    // Analysis parameter controls
    NextChannel,
    PrevChannel,
    NextStream,
    PrevStream,
    SetWindowFn(WindowFunction),
    NextWindowFn,
    PrevWindowFn,
    SetPalette(Palette),
    NextPalette,
    PrevPalette,
    IncFftBits,
    DecFftBits,
    IncUpperRange,
    DecUpperRange,
    IncLowerRange,
    DecLowerRange,

    // Runtime & pipeline events
    WindowOpened(window::Id),
    WindowCloseRequested(window::Id),
    WindowClosed(window::Id),
    #[cfg(target_os = "linux")]
    WaylandDisplayReady(Option<usize>),
    #[cfg(target_os = "linux")]
    WaylandDnd(WaylandDndEvent),
    WindowResized(window::Id, Size),
    ResizeDebounceTick(u64),
    FileHovered,
    FilesHoveredLeft,
    FileDropped(PathBuf),
    KeyPressed {
        window_id: window::Id,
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
