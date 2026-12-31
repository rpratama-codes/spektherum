use std::cell::RefCell;
use std::sync::{Mutex, OnceLock};

use futures::SinkExt;
use iced::Subscription;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSControlStateValue, NSControlStateValueOff, NSControlStateValueOn,
    NSEventModifierFlags, NSMenu, NSMenuItem,
};
use objc2_foundation::{NSInteger, NSObject, NSString};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

use crate::core::palette::Palette;
use crate::core::pipeline::{MAX_FFT_BITS, MAX_RANGE, MIN_FFT_BITS, MIN_RANGE, WindowFunction};
use crate::ui::message::Message;

/// Snapshot of application state reflected in the native macOS menu bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeMenuSnapshot {
    pub palette: Palette,
    pub window_function: WindowFunction,
    pub fft_bits: u32,
    pub lrange: i32,
    pub urange: i32,
    pub channels: usize,
    pub channel: usize,
    pub streams: usize,
    pub stream: usize,
    pub show_file_info: bool,
    pub can_save_spectrogram: bool,
    pub can_save_metadata: bool,
    pub metadata_dirty: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(isize)]
enum MenuAction {
    OpenFile = 1,
    SaveMetadata = 2,
    SaveSpectrogram = 3,
    OpenPreferences = 4,
    Quit = 5,
    PaletteSpektherum = 10,
    PaletteSpectrum = 11,
    PaletteSox = 12,
    PaletteMono = 13,
    IncUpperRange = 20,
    DecUpperRange = 21,
    IncLowerRange = 22,
    DecLowerRange = 23,
    ToggleFileInfo = 24,
    WindowHann = 30,
    WindowHamming = 31,
    WindowBlackmanHarris = 32,
    IncFftBits = 33,
    DecFftBits = 34,
    NextChannel = 35,
    PrevChannel = 36,
    NextStream = 37,
    PrevStream = 38,
    OpenHelp = 40,
    OpenWebsite = 41,
    OpenAbout = 42,
}

impl MenuAction {
    fn from_tag(tag: NSInteger) -> Option<Self> {
        match tag {
            1 => Some(Self::OpenFile),
            2 => Some(Self::SaveMetadata),
            3 => Some(Self::SaveSpectrogram),
            4 => Some(Self::OpenPreferences),
            5 => Some(Self::Quit),
            10 => Some(Self::PaletteSpektherum),
            11 => Some(Self::PaletteSpectrum),
            12 => Some(Self::PaletteSox),
            13 => Some(Self::PaletteMono),
            20 => Some(Self::IncUpperRange),
            21 => Some(Self::DecUpperRange),
            22 => Some(Self::IncLowerRange),
            23 => Some(Self::DecLowerRange),
            24 => Some(Self::ToggleFileInfo),
            30 => Some(Self::WindowHann),
            31 => Some(Self::WindowHamming),
            32 => Some(Self::WindowBlackmanHarris),
            33 => Some(Self::IncFftBits),
            34 => Some(Self::DecFftBits),
            35 => Some(Self::NextChannel),
            36 => Some(Self::PrevChannel),
            37 => Some(Self::NextStream),
            38 => Some(Self::PrevStream),
            40 => Some(Self::OpenHelp),
            41 => Some(Self::OpenWebsite),
            42 => Some(Self::OpenAbout),
            _ => None,
        }
    }

    fn into_message(self) -> Message {
        match self {
            Self::OpenFile => Message::OpenFileDialog,
            Self::SaveMetadata => Message::RequestSaveMetadata,
            Self::SaveSpectrogram => Message::SaveFileDialog,
            Self::OpenPreferences => Message::OpenPreferences,
            Self::Quit => Message::Quit,
            Self::PaletteSpektherum => Message::SetPalette(Palette::Spektherum),
            Self::PaletteSpectrum => Message::SetPalette(Palette::Spectrum),
            Self::PaletteSox => Message::SetPalette(Palette::Sox),
            Self::PaletteMono => Message::SetPalette(Palette::Mono),
            Self::IncUpperRange => Message::IncUpperRange,
            Self::DecUpperRange => Message::DecUpperRange,
            Self::IncLowerRange => Message::IncLowerRange,
            Self::DecLowerRange => Message::DecLowerRange,
            Self::ToggleFileInfo => Message::ToggleFileInfoPanel,
            Self::WindowHann => Message::SetWindowFn(WindowFunction::Hann),
            Self::WindowHamming => Message::SetWindowFn(WindowFunction::Hamming),
            Self::WindowBlackmanHarris => Message::SetWindowFn(WindowFunction::BlackmanHarris),
            Self::IncFftBits => Message::IncFftBits,
            Self::DecFftBits => Message::DecFftBits,
            Self::NextChannel => Message::NextChannel,
            Self::PrevChannel => Message::PrevChannel,
            Self::NextStream => Message::NextStream,
            Self::PrevStream => Message::PrevStream,
            Self::OpenHelp => Message::OpenHelp,
            Self::OpenWebsite => Message::OpenWebsite,
            Self::OpenAbout => Message::OpenAbout,
        }
    }
}

struct MenuChannel {
    tx: UnboundedSender<MenuAction>,
    rx: Mutex<Option<UnboundedReceiver<MenuAction>>>,
}

static MENU_CHANNEL: OnceLock<MenuChannel> = OnceLock::new();

fn menu_channel() -> &'static MenuChannel {
    MENU_CHANNEL.get_or_init(|| {
        let (tx, rx) = mpsc::unbounded_channel();
        MenuChannel {
            tx,
            rx: Mutex::new(Some(rx)),
        }
    })
}

/// Iced subscription delivering native macOS menu bar selections as `Message`s.
pub fn subscription() -> Subscription<Message> {
    Subscription::run(menu_event_stream)
}

fn menu_event_stream() -> impl futures::Stream<Item = Message> {
    iced::stream::channel(16, async move |mut output| {
        let rx_opt = menu_channel()
            .rx
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        let Some(mut rx) = rx_opt else {
            futures::future::pending::<()>().await;
            return;
        };

        while let Some(action) = rx.recv().await {
            if output.send(action.into_message()).await.is_err() {
                break;
            }
        }
    })
}

define_class!(
    // SAFETY:
    // - NSObject has no subclassing requirements.
    // - SpektherumMenuTarget does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct SpektherumMenuTarget;

    impl SpektherumMenuTarget {
        #[unsafe(method(onMenuAction:))]
        fn on_menu_action(&self, sender: &NSMenuItem) {
            if let Some(action) = MenuAction::from_tag(sender.tag()) {
                let _ = menu_channel().tx.send(action);
            }
        }
    }
);

impl SpektherumMenuTarget {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

struct NativeMenuHandle {
    // Kept alive because NSMenuItem::setTarget holds a weak reference.
    _target: Retained<SpektherumMenuTarget>,
    _menubar: Retained<NSMenu>,
    save_metadata: Retained<NSMenuItem>,
    save_spectrogram: Retained<NSMenuItem>,
    palette_spektherum: Retained<NSMenuItem>,
    palette_spectrum: Retained<NSMenuItem>,
    palette_sox: Retained<NSMenuItem>,
    palette_mono: Retained<NSMenuItem>,
    dynamic_range_info: Retained<NSMenuItem>,
    inc_upper_range: Retained<NSMenuItem>,
    dec_upper_range: Retained<NSMenuItem>,
    inc_lower_range: Retained<NSMenuItem>,
    dec_lower_range: Retained<NSMenuItem>,
    toggle_file_info: Retained<NSMenuItem>,
    window_hann: Retained<NSMenuItem>,
    window_hamming: Retained<NSMenuItem>,
    window_blackman_harris: Retained<NSMenuItem>,
    fft_size_info: Retained<NSMenuItem>,
    inc_fft_bits: Retained<NSMenuItem>,
    dec_fft_bits: Retained<NSMenuItem>,
    next_channel: Retained<NSMenuItem>,
    prev_channel: Retained<NSMenuItem>,
    next_stream: Retained<NSMenuItem>,
    prev_stream: Retained<NSMenuItem>,
    last_snapshot: Option<NativeMenuSnapshot>,
}

thread_local! {
    static NATIVE_MENU: RefCell<Option<NativeMenuHandle>> = const { RefCell::new(None) };
}

fn control_state(checked: bool) -> NSControlStateValue {
    if checked {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    }
}

fn make_action_item(
    mtm: MainThreadMarker,
    target: &SpektherumMenuTarget,
    title: &str,
    action: MenuAction,
    key_equiv: &str,
    modifiers: Option<NSEventModifierFlags>,
) -> Retained<NSMenuItem> {
    let ns_title = NSString::from_str(title);
    let ns_key = NSString::from_str(key_equiv);
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc(),
            &ns_title,
            Some(sel!(onMenuAction:)),
            &ns_key,
        )
    };
    item.setTag(action as NSInteger);
    if let Some(mods) = modifiers {
        item.setKeyEquivalentModifierMask(mods);
    }
    let target_obj: &AnyObject = target;
    unsafe {
        item.setTarget(Some(target_obj));
    }
    item
}

fn make_selector_item(
    mtm: MainThreadMarker,
    title: &str,
    selector: Option<Sel>,
    key_equiv: &str,
    modifiers: Option<NSEventModifierFlags>,
) -> Retained<NSMenuItem> {
    let ns_title = NSString::from_str(title);
    let ns_key = NSString::from_str(key_equiv);
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &ns_title, selector, &ns_key)
    };
    if let Some(mods) = modifiers {
        item.setKeyEquivalentModifierMask(mods);
    }
    item
}

fn make_disabled_label_item(mtm: MainThreadMarker, title: &str) -> Retained<NSMenuItem> {
    let item = make_selector_item(mtm, title, None, "", None);
    item.setEnabled(false);
    item
}

fn make_submenu(mtm: MainThreadMarker, title: &str, autoenables: bool) -> Retained<NSMenu> {
    let ns_title = NSString::from_str(title);
    let menu = NSMenu::initWithTitle(mtm.alloc(), &ns_title);
    menu.setAutoenablesItems(autoenables);
    menu
}

fn attach_submenu(mtm: MainThreadMarker, parent: &NSMenu, title: &str, submenu: &NSMenu) {
    let item = make_selector_item(mtm, title, None, "", None);
    item.setSubmenu(Some(submenu));
    parent.addItem(&item);
}

/// Installs the native macOS application menu bar (replacing winit's minimal default)
/// and synchronizes all item labels, checkmarks, and enabled states with `snapshot`.
pub fn install(snapshot: NativeMenuSnapshot) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };

    NATIVE_MENU.with(|slot| {
        if let Some(handle) = slot.borrow_mut().as_mut() {
            handle.apply(&snapshot);
            return;
        }

        let target = SpektherumMenuTarget::new(mtm);
        let menubar = NSMenu::new(mtm);

        // --- App Menu (Spektherum) ---
        let app_menu = make_submenu(mtm, "Spektherum", true);
        let about_item = make_action_item(
            mtm,
            &target,
            "About Spektherum",
            MenuAction::OpenAbout,
            "",
            None,
        );
        let settings_item = make_action_item(
            mtm,
            &target,
            "Settings…",
            MenuAction::OpenPreferences,
            ",",
            Some(NSEventModifierFlags::Command),
        );

        let services_menu = make_submenu(mtm, "Services", true);
        let services_item = make_selector_item(mtm, "Services", None, "", None);
        services_item.setSubmenu(Some(&services_menu));

        let hide_item = make_selector_item(
            mtm,
            "Hide Spektherum",
            Some(sel!(hide:)),
            "h",
            Some(NSEventModifierFlags::Command),
        );
        let hide_others_item = make_selector_item(
            mtm,
            "Hide Others",
            Some(sel!(hideOtherApplications:)),
            "h",
            Some(NSEventModifierFlags::Option | NSEventModifierFlags::Command),
        );
        let show_all_item = make_selector_item(
            mtm,
            "Show All",
            Some(sel!(unhideAllApplications:)),
            "",
            None,
        );
        let quit_item = make_action_item(
            mtm,
            &target,
            "Quit Spektherum",
            MenuAction::Quit,
            "q",
            Some(NSEventModifierFlags::Command),
        );

        app_menu.addItem(&about_item);
        app_menu.addItem(&NSMenuItem::separatorItem(mtm));
        app_menu.addItem(&settings_item);
        app_menu.addItem(&NSMenuItem::separatorItem(mtm));
        app_menu.addItem(&services_item);
        app_menu.addItem(&NSMenuItem::separatorItem(mtm));
        app_menu.addItem(&hide_item);
        app_menu.addItem(&hide_others_item);
        app_menu.addItem(&show_all_item);
        app_menu.addItem(&NSMenuItem::separatorItem(mtm));
        app_menu.addItem(&quit_item);

        let app_menu_item = NSMenuItem::new(mtm);
        app_menu_item.setSubmenu(Some(&app_menu));
        menubar.addItem(&app_menu_item);

        // --- File Menu ---
        let file_menu = make_submenu(mtm, "File", false);
        let open_item = make_action_item(
            mtm,
            &target,
            "Open…",
            MenuAction::OpenFile,
            "o",
            Some(NSEventModifierFlags::Command),
        );
        let save_metadata = make_action_item(
            mtm,
            &target,
            "Save Metadata…",
            MenuAction::SaveMetadata,
            "s",
            Some(NSEventModifierFlags::Command | NSEventModifierFlags::Shift),
        );
        let save_spectrogram = make_action_item(
            mtm,
            &target,
            "Save Spectrogram…",
            MenuAction::SaveSpectrogram,
            "s",
            Some(NSEventModifierFlags::Command),
        );
        let close_window = make_selector_item(
            mtm,
            "Close Window",
            Some(sel!(performClose:)),
            "w",
            Some(NSEventModifierFlags::Command),
        );

        file_menu.addItem(&open_item);
        file_menu.addItem(&NSMenuItem::separatorItem(mtm));
        file_menu.addItem(&save_metadata);
        file_menu.addItem(&save_spectrogram);
        file_menu.addItem(&NSMenuItem::separatorItem(mtm));
        file_menu.addItem(&close_window);
        attach_submenu(mtm, &menubar, "File", &file_menu);

        // --- View Menu ---
        let view_menu = make_submenu(mtm, "View", false);
        let palette_menu = make_submenu(mtm, "Palette", false);
        let palette_spektherum = make_action_item(
            mtm,
            &target,
            Palette::Spektherum.name(),
            MenuAction::PaletteSpektherum,
            "",
            None,
        );
        let palette_spectrum = make_action_item(
            mtm,
            &target,
            Palette::Spectrum.name(),
            MenuAction::PaletteSpectrum,
            "",
            None,
        );
        let palette_sox = make_action_item(
            mtm,
            &target,
            Palette::Sox.name(),
            MenuAction::PaletteSox,
            "",
            None,
        );
        let palette_mono = make_action_item(
            mtm,
            &target,
            Palette::Mono.name(),
            MenuAction::PaletteMono,
            "",
            None,
        );
        palette_menu.addItem(&palette_spektherum);
        palette_menu.addItem(&palette_spectrum);
        palette_menu.addItem(&palette_sox);
        palette_menu.addItem(&palette_mono);
        attach_submenu(mtm, &view_menu, "Palette", &palette_menu);

        let dynamic_range_info = make_disabled_label_item(mtm, "Dynamic Range");
        let inc_upper_range = make_action_item(
            mtm,
            &target,
            "Upper Limit +1 dB",
            MenuAction::IncUpperRange,
            "",
            None,
        );
        let dec_upper_range = make_action_item(
            mtm,
            &target,
            "Upper Limit -1 dB",
            MenuAction::DecUpperRange,
            "",
            None,
        );
        let inc_lower_range = make_action_item(
            mtm,
            &target,
            "Lower Limit +1 dB",
            MenuAction::IncLowerRange,
            "",
            None,
        );
        let dec_lower_range = make_action_item(
            mtm,
            &target,
            "Lower Limit -1 dB",
            MenuAction::DecLowerRange,
            "",
            None,
        );
        let toggle_file_info = make_action_item(
            mtm,
            &target,
            "File Information Panel",
            MenuAction::ToggleFileInfo,
            "i",
            Some(NSEventModifierFlags::Command),
        );
        let full_screen_item = make_selector_item(
            mtm,
            "Enter Full Screen",
            Some(sel!(toggleFullScreen:)),
            "f",
            Some(NSEventModifierFlags::Control | NSEventModifierFlags::Command),
        );

        view_menu.addItem(&NSMenuItem::separatorItem(mtm));
        view_menu.addItem(&dynamic_range_info);
        view_menu.addItem(&inc_upper_range);
        view_menu.addItem(&dec_upper_range);
        view_menu.addItem(&inc_lower_range);
        view_menu.addItem(&dec_lower_range);
        view_menu.addItem(&NSMenuItem::separatorItem(mtm));
        view_menu.addItem(&toggle_file_info);
        view_menu.addItem(&NSMenuItem::separatorItem(mtm));
        view_menu.addItem(&full_screen_item);
        attach_submenu(mtm, &menubar, "View", &view_menu);

        // --- Analysis Menu ---
        let analysis_menu = make_submenu(mtm, "Analysis", false);
        let window_fn_menu = make_submenu(mtm, "Window Function", false);
        let window_hann = make_action_item(
            mtm,
            &target,
            WindowFunction::Hann.name(),
            MenuAction::WindowHann,
            "",
            None,
        );
        let window_hamming = make_action_item(
            mtm,
            &target,
            WindowFunction::Hamming.name(),
            MenuAction::WindowHamming,
            "",
            None,
        );
        let window_blackman_harris = make_action_item(
            mtm,
            &target,
            WindowFunction::BlackmanHarris.name(),
            MenuAction::WindowBlackmanHarris,
            "",
            None,
        );
        window_fn_menu.addItem(&window_hann);
        window_fn_menu.addItem(&window_hamming);
        window_fn_menu.addItem(&window_blackman_harris);
        attach_submenu(mtm, &analysis_menu, "Window Function", &window_fn_menu);

        let fft_size_info = make_disabled_label_item(mtm, "FFT Size");
        let inc_fft_bits = make_action_item(
            mtm,
            &target,
            "Increase FFT Size",
            MenuAction::IncFftBits,
            "",
            None,
        );
        let dec_fft_bits = make_action_item(
            mtm,
            &target,
            "Decrease FFT Size",
            MenuAction::DecFftBits,
            "",
            None,
        );
        let next_channel = make_action_item(
            mtm,
            &target,
            "Next Channel",
            MenuAction::NextChannel,
            "",
            None,
        );
        let prev_channel = make_action_item(
            mtm,
            &target,
            "Previous Channel",
            MenuAction::PrevChannel,
            "",
            None,
        );
        let next_stream = make_action_item(
            mtm,
            &target,
            "Next Stream",
            MenuAction::NextStream,
            "",
            None,
        );
        let prev_stream = make_action_item(
            mtm,
            &target,
            "Previous Stream",
            MenuAction::PrevStream,
            "",
            None,
        );

        analysis_menu.addItem(&NSMenuItem::separatorItem(mtm));
        analysis_menu.addItem(&fft_size_info);
        analysis_menu.addItem(&inc_fft_bits);
        analysis_menu.addItem(&dec_fft_bits);
        analysis_menu.addItem(&NSMenuItem::separatorItem(mtm));
        analysis_menu.addItem(&next_channel);
        analysis_menu.addItem(&prev_channel);
        analysis_menu.addItem(&next_stream);
        analysis_menu.addItem(&prev_stream);
        attach_submenu(mtm, &menubar, "Analysis", &analysis_menu);

        // --- Window Menu ---
        let window_menu = make_submenu(mtm, "Window", true);
        let minimize_item = make_selector_item(
            mtm,
            "Minimize",
            Some(sel!(performMiniaturize:)),
            "m",
            Some(NSEventModifierFlags::Command),
        );
        let zoom_item = make_selector_item(mtm, "Zoom", Some(sel!(performZoom:)), "", None);
        let bring_all_item = make_selector_item(
            mtm,
            "Bring All to Front",
            Some(sel!(arrangeInFront:)),
            "",
            None,
        );
        window_menu.addItem(&minimize_item);
        window_menu.addItem(&zoom_item);
        window_menu.addItem(&NSMenuItem::separatorItem(mtm));
        window_menu.addItem(&bring_all_item);
        attach_submenu(mtm, &menubar, "Window", &window_menu);

        // --- Help Menu ---
        let help_menu = make_submenu(mtm, "Help", false);
        let manual_item = make_action_item(
            mtm,
            &target,
            "Online Manual",
            MenuAction::OpenHelp,
            "",
            None,
        );
        let website_item = make_action_item(
            mtm,
            &target,
            "Spektherum Website",
            MenuAction::OpenWebsite,
            "",
            None,
        );
        help_menu.addItem(&manual_item);
        help_menu.addItem(&website_item);
        attach_submenu(mtm, &menubar, "Help", &help_menu);

        // Register menus with NSApplication
        let app = NSApplication::sharedApplication(mtm);
        app.setServicesMenu(Some(&services_menu));
        app.setWindowsMenu(Some(&window_menu));
        app.setHelpMenu(Some(&help_menu));
        app.setMainMenu(Some(&menubar));

        let mut handle = NativeMenuHandle {
            _target: target,
            _menubar: menubar,
            save_metadata,
            save_spectrogram,
            palette_spektherum,
            palette_spectrum,
            palette_sox,
            palette_mono,
            dynamic_range_info,
            inc_upper_range,
            dec_upper_range,
            inc_lower_range,
            dec_lower_range,
            toggle_file_info,
            window_hann,
            window_hamming,
            window_blackman_harris,
            fft_size_info,
            inc_fft_bits,
            dec_fft_bits,
            next_channel,
            prev_channel,
            next_stream,
            prev_stream,
            last_snapshot: None,
        };
        handle.apply(&snapshot);
        *slot.borrow_mut() = Some(handle);
    });
}

/// Updates the installed native macOS menu bar if any tracked state changed.
/// Safe no-op if called off the main thread (e.g. during unit tests) or before installation.
pub fn sync(snapshot: NativeMenuSnapshot) {
    if MainThreadMarker::new().is_none() {
        return;
    }

    NATIVE_MENU.with(|slot| {
        if let Some(handle) = slot.borrow_mut().as_mut() {
            handle.apply(&snapshot);
        }
    });
}

impl NativeMenuHandle {
    fn apply(&mut self, state: &NativeMenuSnapshot) {
        if self.last_snapshot.as_ref() == Some(state) {
            return;
        }

        let save_meta_title = if state.metadata_dirty {
            "Save Metadata… •"
        } else {
            "Save Metadata…"
        };
        self.save_metadata
            .setTitle(&NSString::from_str(save_meta_title));
        self.save_metadata.setEnabled(state.can_save_metadata);
        self.save_spectrogram.setEnabled(state.can_save_spectrogram);

        self.palette_spektherum
            .setState(control_state(state.palette == Palette::Spektherum));
        self.palette_spectrum
            .setState(control_state(state.palette == Palette::Spectrum));
        self.palette_sox
            .setState(control_state(state.palette == Palette::Sox));
        self.palette_mono
            .setState(control_state(state.palette == Palette::Mono));

        self.dynamic_range_info
            .setTitle(&NSString::from_str(&format!(
                "Dynamic Range ({}..{} dB)",
                state.lrange, state.urange
            )));
        self.inc_upper_range.setEnabled(state.urange < MAX_RANGE);
        self.dec_upper_range
            .setEnabled(state.urange > state.lrange + 1);
        self.inc_lower_range
            .setEnabled(state.lrange < state.urange - 1);
        self.dec_lower_range.setEnabled(state.lrange > MIN_RANGE);

        self.toggle_file_info
            .setState(control_state(state.show_file_info));

        self.window_hann
            .setState(control_state(state.window_function == WindowFunction::Hann));
        self.window_hamming.setState(control_state(
            state.window_function == WindowFunction::Hamming,
        ));
        self.window_blackman_harris.setState(control_state(
            state.window_function == WindowFunction::BlackmanHarris,
        ));

        self.fft_size_info.setTitle(&NSString::from_str(&format!(
            "FFT Size ({})",
            1usize << state.fft_bits
        )));
        self.inc_fft_bits.setEnabled(state.fft_bits < MAX_FFT_BITS);
        self.dec_fft_bits.setEnabled(state.fft_bits > MIN_FFT_BITS);

        let ch_title = if state.channels > 0 {
            format!("Next Channel ({}/{})", state.channel + 1, state.channels)
        } else {
            "Next Channel".to_string()
        };
        self.next_channel.setTitle(&NSString::from_str(&ch_title));
        self.next_channel.setEnabled(state.channels > 1);
        self.prev_channel.setEnabled(state.channels > 1);

        let st_title = if state.streams > 0 {
            format!("Next Stream ({}/{})", state.stream + 1, state.streams)
        } else {
            "Next Stream".to_string()
        };
        self.next_stream.setTitle(&NSString::from_str(&st_title));
        self.next_stream.setEnabled(state.streams > 1);
        self.prev_stream.setEnabled(state.streams > 1);

        self.last_snapshot = Some(state.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_action_tags_roundtrip_to_messages() {
        let tags = [
            1, 2, 3, 4, 5, 10, 11, 12, 13, 20, 21, 22, 23, 24, 30, 31, 32, 33, 34, 35, 36, 37, 38,
            40, 41, 42,
        ];
        for tag in tags {
            let action = MenuAction::from_tag(tag).expect("known tag should decode");
            assert_eq!(action as NSInteger, tag);
            let _ = action.into_message();
        }
        assert!(MenuAction::from_tag(0).is_none());
        assert!(MenuAction::from_tag(999).is_none());
    }

    #[test]
    fn control_state_maps_booleans_to_appkit_constants() {
        assert_eq!(control_state(true), NSControlStateValueOn);
        assert_eq!(control_state(false), NSControlStateValueOff);
    }
}
