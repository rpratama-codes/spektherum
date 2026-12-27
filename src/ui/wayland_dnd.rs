use std::collections::HashMap;
use std::io::{ErrorKind, Read};
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use iced::window::raw_window_handle::RawDisplayHandle;
use wayland_client::backend::{Backend, ObjectId, WaylandError};
use wayland_client::protocol::wl_data_device_manager::DndAction;
use wayland_client::protocol::{
    wl_data_device, wl_data_device_manager, wl_data_offer, wl_registry, wl_seat,
};
use wayland_client::{
    Connection, Dispatch, DispatchError, Proxy, QueueHandle, WEnum, delegate_noop,
};

/// Drag-and-drop events forwarded from the native Wayland `wl_data_device` listener.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaylandDndEvent {
    FileHovered,
    FilesHoveredLeft,
    FileDropped(PathBuf),
}

/// Extracts the raw `*mut wl_display` address from an Iced window if it is running
/// on a Wayland display server. Returns `None` on X11/Xorg/XWayland or other platforms,
/// where `winit` handles drag-and-drop natively.
pub fn extract_wayland_display(win: &dyn iced::window::Window) -> Option<usize> {
    let handle = win.display_handle().ok()?;
    match handle.as_raw() {
        RawDisplayHandle::Wayland(wl) => Some(wl.display.as_ptr() as usize),
        _ => None,
    }
}

/// Spawns a background Wayland `wl_data_device` listener attached to `winit`'s `wl_display`.
///
/// `winit 0.30` implements Xdnd on X11 but does not implement Wayland drag-and-drop.
/// Attaching a dedicated `wl_event_queue` to the foreign `wl_display` enables native
/// Wayland file drag-and-drop (Nautilus, Dolphin, Thunar, etc.) without affecting X11.
///
/// # Safety
/// `display_ptr` must be a valid `*mut wl_display` pointer obtained from the active
/// Iced window's `RawDisplayHandle::Wayland`.
pub fn run_wayland_dnd_loop<F>(display_ptr: usize, on_event: F)
where
    F: Fn(WaylandDndEvent) + Send + Sync + 'static,
{
    if display_ptr == 0 {
        return;
    }

    // Give iced's internal `smithay-clipboard` worker enough time to finish its initial
    // `get_data_device` bind first; compositors such as GNOME Mutter route DnD focus to
    // the most recently created `wl_data_device` for the client.
    std::thread::sleep(Duration::from_millis(250));

    let backend = unsafe { Backend::from_foreign_display(display_ptr as *mut _) };
    let conn = Connection::from_backend(backend);
    let mut event_queue = conn.new_event_queue::<DndState>();
    let qh = event_queue.handle();

    let display = conn.display();
    let _registry = display.get_registry(&qh, ());

    let mut state = DndState::new(Arc::new(on_event));

    // Initial roundtrips: first discovers globals (wl_data_device_manager, wl_seat),
    // second ensures data devices are created even if seats arrived before the manager.
    if event_queue.roundtrip(&mut state).is_err() {
        return;
    }
    state.ensure_data_devices(&qh);
    if event_queue.roundtrip(&mut state).is_err() {
        return;
    }

    loop {
        // Drain all already-queued events first.
        match drain_pending(&mut event_queue, &mut state) {
            Ok(()) => {}
            Err(err) if is_transient_dispatch_error(&err) => {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            Err(_) => break,
        }

        // Flush any outgoing accept/set_actions/receive/finish requests.
        match conn.flush() {
            Ok(()) => {}
            Err(WaylandError::Io(ref e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
            Err(_) => break,
        }

        // Block waiting for the next event on the shared Wayland socket.
        match event_queue.blocking_dispatch(&mut state) {
            Ok(_) => {}
            Err(err) if is_transient_dispatch_error(&err) => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(_) => break,
        }
    }
}

fn drain_pending(
    event_queue: &mut wayland_client::EventQueue<DndState>,
    state: &mut DndState,
) -> Result<(), DispatchError> {
    loop {
        if event_queue.dispatch_pending(state)? == 0 {
            return Ok(());
        }
    }
}

fn is_transient_dispatch_error(err: &DispatchError) -> bool {
    matches!(
        err,
        DispatchError::Backend(WaylandError::Io(io_err))
            if matches!(io_err.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted)
    )
}

const PREFERRED_MIMES: &[&str] = &[
    "text/uri-list",
    "x-special/gnome-copied-files",
    "text/plain;charset=utf-8",
    "text/plain",
];

struct OfferInfo {
    mime_types: Vec<String>,
    source_actions: DndAction,
    selected_action: DndAction,
}

impl Default for OfferInfo {
    fn default() -> Self {
        Self {
            mime_types: Vec::new(),
            source_actions: DndAction::None,
            selected_action: DndAction::None,
        }
    }
}

struct ActiveDnd {
    offer: wl_data_offer::WlDataOffer,
    serial: u32,
    accepted_mime: Option<String>,
    negotiated_actions: Option<(DndAction, DndAction)>,
    notified_hover: bool,
}

struct DndState {
    manager: Option<wl_data_device_manager::WlDataDeviceManager>,
    seats: Vec<wl_seat::WlSeat>,
    data_devices: HashMap<ObjectId, wl_data_device::WlDataDevice>,
    offers: HashMap<ObjectId, OfferInfo>,
    active_dnd: Option<ActiveDnd>,
    on_event: Arc<dyn Fn(WaylandDndEvent) + Send + Sync>,
}

impl DndState {
    fn new(on_event: Arc<dyn Fn(WaylandDndEvent) + Send + Sync>) -> Self {
        Self {
            manager: None,
            seats: Vec::new(),
            data_devices: HashMap::new(),
            offers: HashMap::new(),
            active_dnd: None,
            on_event,
        }
    }

    fn ensure_data_devices(&mut self, qh: &QueueHandle<Self>) {
        let Some(mgr) = &self.manager else {
            return;
        };
        for seat in &self.seats {
            let sid = seat.id();
            if let std::collections::hash_map::Entry::Vacant(entry) = self.data_devices.entry(sid) {
                let device = mgr.get_data_device(seat, qh, ());
                entry.insert(device);
            }
        }
    }

    fn choose_mime(&self, offer_id: &ObjectId) -> Option<String> {
        let info = self.offers.get(offer_id)?;
        PREFERRED_MIMES.iter().find_map(|&pref| {
            info.mime_types
                .iter()
                .find(|m| m.eq_ignore_ascii_case(pref))
                .cloned()
        })
    }

    fn negotiate_offer(&mut self, conn: &Connection, force: bool) {
        let Some(active) = &mut self.active_dnd else {
            return;
        };
        let offer_id = active.offer.id();
        let (chosen_mime, source_actions) = match self.offers.get(&offer_id) {
            Some(info) => {
                let mime = PREFERRED_MIMES.iter().find_map(|&pref| {
                    info.mime_types
                        .iter()
                        .find(|m| m.eq_ignore_ascii_case(pref))
                        .cloned()
                });
                (mime, info.source_actions)
            }
            None => (None, DndAction::None),
        };

        let target_actions = if chosen_mime.is_some() {
            choose_dnd_actions(source_actions)
        } else {
            (DndAction::None, DndAction::None)
        };

        let mime_changed = active.accepted_mime != chosen_mime;
        let actions_changed = active.negotiated_actions != Some(target_actions);

        if force || mime_changed {
            active.offer.accept(active.serial, chosen_mime.clone());
            active.accepted_mime = chosen_mime;
        }
        if active.offer.version() >= 3 && (force || actions_changed) {
            active.offer.set_actions(target_actions.0, target_actions.1);
            active.negotiated_actions = Some(target_actions);
        }

        if force || mime_changed || actions_changed {
            let _ = conn.flush();
        }

        let should_hover = active.accepted_mime.is_some();
        if should_hover && !active.notified_hover {
            active.notified_hover = true;
            (self.on_event)(WaylandDndEvent::FileHovered);
        } else if !should_hover && active.notified_hover {
            active.notified_hover = false;
            (self.on_event)(WaylandDndEvent::FilesHoveredLeft);
        }
    }

    fn clear_active_dnd(&mut self, notify_leave: bool) {
        if let Some(active) = self.active_dnd.take() {
            self.offers.remove(&active.offer.id());
            active.offer.destroy();
            if notify_leave && active.notified_hover {
                (self.on_event)(WaylandDndEvent::FilesHoveredLeft);
            }
        }
    }
}

/// Selects safe non-destructive Wayland DnD actions based on `source_actions`.
/// Always prefers `Copy` and never accepts destructive `Move`.
fn choose_dnd_actions(source_actions: DndAction) -> (DndAction, DndAction) {
    if source_actions.is_empty() || source_actions.contains(DndAction::Copy) {
        (DndAction::Copy, DndAction::Copy)
    } else if source_actions.contains(DndAction::Ask) {
        (DndAction::Copy | DndAction::Ask, DndAction::Ask)
    } else {
        (DndAction::Copy, DndAction::Copy)
    }
}

delegate_noop!(DndState: ignore wl_data_device_manager::WlDataDeviceManager);

impl Dispatch<wl_seat::WlSeat, ()> for DndState {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(caps),
        } = event
            && caps.contains(wl_seat::Capability::Keyboard)
        {
            // Ensure we have an active data device whenever keyboard capability is advertised.
            if let Some(mgr) = &state.manager {
                let sid = seat.id();
                if let std::collections::hash_map::Entry::Vacant(entry) =
                    state.data_devices.entry(sid)
                {
                    entry.insert(mgr.get_data_device(seat, qh, ()));
                }
            }
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for DndState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_data_device_manager" if state.manager.is_none() => {
                    let mgr = registry.bind::<wl_data_device_manager::WlDataDeviceManager, _, _>(
                        name,
                        version.min(3),
                        qh,
                        (),
                    );
                    state.manager = Some(mgr);
                    state.ensure_data_devices(qh);
                }
                "wl_seat" => {
                    let seat = registry.bind::<wl_seat::WlSeat, _, _>(name, version.min(9), qh, ());
                    state.seats.push(seat);
                    state.ensure_data_devices(qh);
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_data_device::WlDataDevice, ()> for DndState {
    fn event(
        state: &mut Self,
        _device: &wl_data_device::WlDataDevice,
        event: wl_data_device::Event,
        _data: &(),
        conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::DataOffer { id: offer } => {
                state.offers.insert(offer.id(), OfferInfo::default());
            }
            wl_data_device::Event::Enter {
                serial,
                surface: _,
                x: _,
                y: _,
                id,
            } => {
                let Some(offer) = id else {
                    state.clear_active_dnd(true);
                    return;
                };

                let offer_id = offer.id();
                // Preserve offer state if the compositor transitioned between subsurfaces
                // (e.g., CSD titlebar/border -> main surface) reusing the same wl_data_offer.
                let same_offer = state
                    .active_dnd
                    .as_ref()
                    .is_some_and(|prev| prev.offer.id() == offer_id);

                if same_offer {
                    if let Some(active) = &mut state.active_dnd {
                        active.serial = serial;
                    }
                    state.negotiate_offer(conn, true);
                } else {
                    state.clear_active_dnd(false);
                    state.offers.entry(offer_id).or_default();
                    state.active_dnd = Some(ActiveDnd {
                        offer,
                        serial,
                        accepted_mime: None,
                        negotiated_actions: None,
                        notified_hover: false,
                    });
                    state.negotiate_offer(conn, true);
                }
            }
            wl_data_device::Event::Motion { .. } => {
                state.negotiate_offer(conn, false);
            }
            wl_data_device::Event::Leave => {
                state.clear_active_dnd(true);
            }
            wl_data_device::Event::Drop => {
                let Some(active) = state.active_dnd.take() else {
                    return;
                };
                let offer_id = active.offer.id();
                let mime = active
                    .accepted_mime
                    .or_else(|| state.choose_mime(&offer_id));
                let offer_info = state.offers.remove(&offer_id).unwrap_or_default();

                let Some(mime) = mime else {
                    active.offer.destroy();
                    let _ = conn.flush();
                    if active.notified_hover {
                        (state.on_event)(WaylandDndEvent::FilesHoveredLeft);
                    }
                    return;
                };

                let Ok((mut reader, writer)) = std::io::pipe() else {
                    active.offer.destroy();
                    let _ = conn.flush();
                    (state.on_event)(WaylandDndEvent::FilesHoveredLeft);
                    return;
                };

                active.offer.receive(mime, writer.as_fd());
                // Close our write end immediately so `reader` observes EOF once the
                // drag source finishes writing and closes its duplicate descriptor.
                drop(writer);
                let _ = conn.flush();

                let offer = active.offer;
                let selected_action = offer_info.selected_action;
                let conn = conn.clone();
                let on_event = state.on_event.clone();

                std::thread::spawn(move || {
                    let mut buf = Vec::new();
                    let _ = reader.read_to_end(&mut buf);

                    // Per Wayland wl_data_offer v3 spec, `finish` must only be sent
                    // when a non-none action was selected by the compositor.
                    if offer.version() >= 3 && !selected_action.is_empty() {
                        offer.finish();
                    }
                    offer.destroy();
                    let _ = conn.flush();

                    let paths = parse_dropped_payload(&buf);
                    if let Some(selected) = select_dropped_path(paths) {
                        on_event(WaylandDndEvent::FileDropped(selected));
                    } else {
                        on_event(WaylandDndEvent::FilesHoveredLeft);
                    }
                });
            }
            wl_data_device::Event::Selection { id: Some(offer) } => {
                // Clipboard selection is handled by smithay-clipboard; clean up our proxy.
                state.offers.remove(&offer.id());
                offer.destroy();
            }
            _ => {}
        }
    }

    wayland_client::event_created_child!(DndState, wl_data_device::WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ()),
    ]);
}

impl Dispatch<wl_data_offer::WlDataOffer, ()> for DndState {
    fn event(
        state: &mut Self,
        offer: &wl_data_offer::WlDataOffer,
        event: wl_data_offer::Event,
        _data: &(),
        conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        let offer_id = offer.id();
        let is_active = state
            .active_dnd
            .as_ref()
            .is_some_and(|a| a.offer.id() == offer_id);

        match event {
            wl_data_offer::Event::Offer { mime_type } => {
                state
                    .offers
                    .entry(offer_id)
                    .or_default()
                    .mime_types
                    .push(mime_type);
                if is_active {
                    state.negotiate_offer(conn, false);
                }
            }
            wl_data_offer::Event::SourceActions {
                source_actions: WEnum::Value(actions),
            } => {
                state.offers.entry(offer_id).or_default().source_actions = actions;
                if is_active {
                    state.negotiate_offer(conn, false);
                }
            }
            wl_data_offer::Event::Action {
                dnd_action: WEnum::Value(action),
            } => {
                state.offers.entry(offer_id).or_default().selected_action = action;
            }
            _ => {}
        }
    }
}

/// Picks the best path from a dropped list: prefers the first regular file,
/// falling back to the first entry so directory/missing-file notices still show.
pub fn select_dropped_path(paths: Vec<PathBuf>) -> Option<PathBuf> {
    if let Some(file) = paths.iter().find(|p| p.is_file()) {
        return Some(file.clone());
    }
    paths.into_iter().next()
}

fn local_hostname() -> Option<String> {
    std::env::var("HOSTNAME")
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Parses a dropped Wayland `text/uri-list`, `x-special/gnome-copied-files`, or plain
/// path payload into local filesystem paths.
pub fn parse_dropped_payload(data: &[u8]) -> Vec<PathBuf> {
    parse_dropped_payload_with_host(data, local_hostname().as_deref())
}

fn parse_dropped_payload_with_host(data: &[u8], local_host: Option<&str>) -> Vec<PathBuf> {
    let text = String::from_utf8_lossy(data);
    let mut paths = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim_matches(|c: char| c == '\0' || c.is_whitespace());
        if line.is_empty()
            || line.starts_with('#')
            || line.eq_ignore_ascii_case("copy")
            || line.eq_ignore_ascii_case("cut")
        {
            continue;
        }

        if let Some(rest) = line.strip_prefix("file://") {
            let encoded_path = if rest.starts_with('/') {
                rest
            } else if let Some((host, path_part)) = rest.split_once('/') {
                let is_local = host.eq_ignore_ascii_case("localhost")
                    || local_host.is_some_and(|h| host.eq_ignore_ascii_case(h));
                if is_local {
                    // Keep the leading '/'
                    &rest[host.len()..]
                } else {
                    let _ = path_part;
                    continue;
                }
            } else {
                continue;
            };
            let decoded = percent_decode_utf8(encoded_path);
            let clean = decoded.trim_end_matches('\0');
            if clean.starts_with('/') {
                paths.push(PathBuf::from(clean));
            }
        } else if line.starts_with('/') {
            paths.push(PathBuf::from(line));
        }
    }

    paths
}

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_uri_list_with_spaces_utf8_comments_nul_and_local_host() {
        let payload = concat!(
            "# comment line\r\n",
            "file:///home/user/My%20Music/01%20-%20%E9%9F%B3%E6%A5%BD.flac\0\r\n",
            "file://localhost/tmp/test%2Btrack.mp3\n",
            "file://workstation/tmp/local_host_song.wav\r\n",
            "file://remote-host/ignored.wav\r\n",
            "https://example.com/ignored.mp3\r\n",
        );

        let paths = parse_dropped_payload_with_host(payload.as_bytes(), Some("workstation"));
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/home/user/My Music/01 - 音楽.flac"),
                PathBuf::from("/tmp/test+track.mp3"),
                PathBuf::from("/tmp/local_host_song.wav"),
            ]
        );
    }

    #[test]
    fn parses_gnome_copied_files_and_plain_paths() {
        let gnome_payload = "copy\nfile:///home/user/song%20(1).wav\0\n";
        assert_eq!(
            parse_dropped_payload(gnome_payload.as_bytes()),
            vec![PathBuf::from("/home/user/song (1).wav")]
        );

        let plain_payload = "/tmp/direct path/audio.ogg\0\n";
        assert_eq!(
            parse_dropped_payload(plain_payload.as_bytes()),
            vec![PathBuf::from("/tmp/direct path/audio.ogg")]
        );
    }

    #[test]
    fn choose_dnd_actions_never_accepts_destructive_move() {
        assert_eq!(
            choose_dnd_actions(DndAction::Copy | DndAction::Move),
            (DndAction::Copy, DndAction::Copy)
        );
        assert_eq!(
            choose_dnd_actions(DndAction::None),
            (DndAction::Copy, DndAction::Copy)
        );
        assert_eq!(
            choose_dnd_actions(DndAction::Ask),
            (DndAction::Copy | DndAction::Ask, DndAction::Ask)
        );
        let (supported, preferred) = choose_dnd_actions(DndAction::Move);
        assert!(!supported.contains(DndAction::Move));
        assert!(!preferred.contains(DndAction::Move));
    }

    #[test]
    fn percent_decode_preserves_invalid_escape_sequences() {
        assert_eq!(percent_decode_utf8("/tmp/100%_real%2"), "/tmp/100%_real%2");
        assert_eq!(percent_decode_utf8("/tmp/a%20b%2Fc"), "/tmp/a b/c");
    }
}
