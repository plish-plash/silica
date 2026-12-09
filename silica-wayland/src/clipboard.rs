//! The clipboard and the primary selection, through `wl_data_device` and the primary selection protocol. Drag and drop,
//! through the same data device, is in `drag.rs`.

use std::{
    cell::RefCell,
    fs::File,
    io::{Read, Write},
    os::fd::{AsFd, OwnedFd},
    rc::Rc,
    sync::mpsc,
    time::Duration,
};

use silica_app::App;
use smithay_client_toolkit::{
    data_device_manager::{
        DataDeviceManagerState, ReadPipe, WritePipe, data_device::DataDevice, data_source::CopyPasteSource,
    },
    primary_selection::{
        PrimarySelectionManagerState, device::PrimarySelectionDevice, selection::PrimarySelectionSource,
    },
};
use wayland_client::{
    Connection, QueueHandle,
    protocol::{wl_data_source::WlDataSource, wl_seat::WlSeat},
};
use wayland_protocols::wp::primary_selection::zv1::client::zwp_primary_selection_source_v1::ZwpPrimarySelectionSourceV1;

use crate::runtime::Runtime;

/// The text types offered, and accepted in this order of preference.
pub(crate) const MIME_TYPES: [&str; 5] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "TEXT",
    "STRING",
];

/// How long reading another app's selection may take before it is given up.
const READ_TIMEOUT: Duration = Duration::from_millis(500);

/// The app's side of both selections: the devices of the seat, and the text the app offers, if it owns a selection.
pub(crate) struct Selections<A: App> {
    pub(crate) conn: Connection,
    pub(crate) qh: QueueHandle<Runtime<A>>,
    pub(crate) data_manager: Option<DataDeviceManagerState>,
    primary_manager: Option<PrimarySelectionManagerState>,
    pub(crate) data_device: Option<DataDevice>,
    primary_device: Option<PrimarySelectionDevice>,
    /// The serial of the latest key or button press, which setting a selection must cite.
    pub serial: Option<u32>,
    clipboard: Option<(CopyPasteSource, String)>,
    primary: Option<(PrimarySelectionSource, String)>,
    /// The app's own drag, while the compositor runs it.
    pub(crate) drag: Option<crate::drag::OwnDrag>,
}

pub(crate) type SharedSelections<A> = Rc<RefCell<Selections<A>>>;

impl<A: App> Selections<A> {
    pub fn new(
        conn: &Connection,
        qh: &QueueHandle<Runtime<A>>,
        data_manager: Option<DataDeviceManagerState>,
        primary_manager: Option<PrimarySelectionManagerState>,
    ) -> Self {
        Selections {
            conn: conn.clone(),
            qh: qh.clone(),
            data_manager,
            primary_manager,
            data_device: None,
            primary_device: None,
            serial: None,
            clipboard: None,
            primary: None,
            drag: None,
        }
    }
    /// Gets the devices of `seat`, if there are none yet. Only the first seat has selections.
    pub fn add_seat(&mut self, seat: &WlSeat) {
        if self.data_device.is_none()
            && let Some(manager) = &self.data_manager
        {
            self.data_device = Some(manager.get_data_device(&self.qh, seat));
        }
        if self.primary_device.is_none()
            && let Some(manager) = &self.primary_manager
        {
            self.primary_device = Some(manager.get_selection_device(&self.qh, seat));
        }
    }
    /// Writes the app's clipboard text to another app that asked for it with `mime`.
    pub fn send_clipboard(&self, source: &WlDataSource, mime: &str, pipe: WritePipe) {
        if let Some((own, text)) = &self.clipboard
            && own.inner() == source
            && MIME_TYPES.contains(&mime)
        {
            write_in_background(pipe.into(), text.clone());
        }
    }
    /// Writes the app's primary selection to another app that asked for it with `mime`.
    pub fn send_primary(&self, source: &ZwpPrimarySelectionSourceV1, mime: &str, pipe: WritePipe) {
        if let Some((own, text)) = &self.primary
            && own.inner() == source
            && MIME_TYPES.contains(&mime)
        {
            write_in_background(pipe.into(), text.clone());
        }
    }
    /// Another app took the clipboard.
    pub fn clipboard_cancelled(&mut self, source: &WlDataSource) {
        if self.clipboard.as_ref().is_some_and(|(own, _)| own.inner() == source) {
            self.clipboard = None;
        }
    }
    /// Another app took the primary selection.
    pub fn primary_cancelled(&mut self, source: &ZwpPrimarySelectionSourceV1) {
        if self.primary.as_ref().is_some_and(|(own, _)| own.inner() == source) {
            self.primary = None;
        }
    }
}

/// Writes `text` to `fd` on a thread of its own, so that a slow reader doesn't hold up the UI.
pub(crate) fn write_in_background(fd: OwnedFd, text: String) {
    std::thread::spawn(move || {
        let _ = File::from(fd).write_all(text.as_bytes());
    });
}

/// Reads another app's selection from `pipe`, waiting at most [`READ_TIMEOUT`].
pub(crate) fn read(conn: &Connection, pipe: ReadPipe) -> Option<String> {
    let file = File::from(pipe.as_fd().try_clone_to_owned().ok()?);
    drop(pipe);
    // The other app is asked for the text only once the request reaches the compositor.
    conn.flush().ok()?;
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut file = file;
        let mut bytes = Vec::new();
        let _ = sender.send(file.read_to_end(&mut bytes).map(|_| bytes));
    });
    let bytes = receiver.recv_timeout(READ_TIMEOUT).ok()?.ok()?;
    String::from_utf8(bytes).ok()
}

/// The text type to ask for among those offered.
pub(crate) fn pick_mime(offered: &[String]) -> Option<String> {
    MIME_TYPES
        .iter()
        .find(|mime| offered.iter().any(|offered| offered == *mime))
        .map(|mime| mime.to_string())
}

/// The clipboard that each GUI of the app is given.
pub(crate) struct WaylandClipboard<A: App>(pub SharedSelections<A>);

impl<A: App> silica_gui::Clipboard for WaylandClipboard<A> {
    fn text(&mut self) -> Option<String> {
        let selections = self.0.borrow();
        // Reading the app's own selection through a pipe would wait for the app itself.
        if let Some((_, text)) = &selections.clipboard {
            return Some(text.clone());
        }
        let offer = selections.data_device.as_ref()?.data().selection_offer()?;
        let mime = offer.with_mime_types(pick_mime)?;
        read(&selections.conn, offer.receive(mime).ok()?)
    }
    fn set_text(&mut self, text: &str) {
        let mut selections = self.0.borrow_mut();
        let selections = &mut *selections;
        let (Some(manager), Some(device), Some(serial)) =
            (&selections.data_manager, &selections.data_device, selections.serial)
        else {
            log::warn!("can't write to the clipboard: the compositor has no data device, or there was no input yet");
            return;
        };
        let source = manager.create_copy_paste_source(&selections.qh, MIME_TYPES);
        source.set_selection(device, serial);
        selections.clipboard = Some((source, text.to_string()));
    }
    fn primary_text(&mut self) -> Option<String> {
        let selections = self.0.borrow();
        if let Some((_, text)) = &selections.primary {
            return Some(text.clone());
        }
        let offer = selections.primary_device.as_ref()?.data().selection_offer()?;
        let mime = offer.with_mime_types(pick_mime)?;
        read(&selections.conn, offer.receive(mime).ok()?)
    }
    fn set_primary_text(&mut self, text: &str) {
        let mut selections = self.0.borrow_mut();
        let selections = &mut *selections;
        let (Some(manager), Some(device), Some(serial)) = (
            &selections.primary_manager,
            &selections.primary_device,
            selections.serial,
        ) else {
            return;
        };
        let source = manager.create_selection_source(&selections.qh, MIME_TYPES);
        source.set_selection(device, serial);
        selections.primary = Some((source, text.to_string()));
    }
}
