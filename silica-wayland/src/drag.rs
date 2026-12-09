//! Drag and drop through `wl_data_device`: drags that start in a GUI go to the compositor, so they can leave the
//! window, and drags over a window, the app's own or another app's, go to its GUI.

use std::{
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
};

use silica_app::{App, WindowId};
use silica_gui::{DragData, DragKind, PhysicalPoint};
use smithay_client_toolkit::data_device_manager::{
    WritePipe,
    data_device::DataDeviceHandler,
    data_offer::{DataOfferHandler, DragOffer},
    data_source::DragSource,
};
use wayland_client::{
    Connection, QueueHandle,
    protocol::{
        wl_data_device::WlDataDevice, wl_data_device_manager::DndAction, wl_data_source::WlDataSource,
        wl_surface::WlSurface,
    },
};

use crate::{
    clipboard::{MIME_TYPES, Selections, pick_mime, read, write_in_background},
    runtime::Runtime,
};

/// The type of a list of files, as `file://` URIs, one to a line.
const URI_LIST: &str = "text/uri-list";

/// The type a drag of an app's own value is offered as: private to this process, so that only its own windows accept
/// it, and the value itself never goes through a pipe.
fn value_mime() -> String {
    format!("application/x-silica-value-{}", std::process::id())
}

/// A drag of the app's own that the compositor runs, with what it carries.
pub(crate) struct OwnDrag {
    source: DragSource,
    data: DragData,
}

/// A drag over one of the app's windows.
pub(crate) struct DragOver {
    window: WindowId,
    /// The type the GUI accepts where the drag last moved, which a drop asks for.
    mime: Option<String>,
}

impl<A: App> Selections<A> {
    /// Starts the compositor's drag of `data`, from `origin`, citing the press that is still held. Returns whether it
    /// started.
    pub fn start_drag(&mut self, origin: &WlSurface, data: DragData) -> bool {
        let (Some(manager), Some(device), Some(serial)) = (&self.data_manager, &self.data_device, self.serial) else {
            log::warn!("can't start a drag: the compositor has no data device, or there was no press");
            return false;
        };
        let mut mimes = Vec::new();
        if data.kinds().iter().any(|kind| matches!(kind, DragKind::Value(_))) {
            mimes.push(value_mime());
        }
        if data.get_files().is_some() {
            mimes.push(URI_LIST.to_string());
        }
        if data.get_text().is_some() {
            mimes.extend(MIME_TYPES.iter().map(|mime| mime.to_string()));
        }
        let source = manager.create_drag_and_drop_source(&self.qh, mimes, DndAction::Copy);
        source.start_drag(device, origin, None, serial);
        self.drag = Some(OwnDrag { source, data });
        true
    }
    /// What the app's own drag carries, if one is in progress.
    pub fn own_drag(&self) -> Option<&DragData> {
        self.drag.as_ref().map(|drag| &drag.data)
    }
    /// Whether `source` is the app's own drag's.
    pub fn is_drag_source(&self, source: &WlDataSource) -> bool {
        self.drag.as_ref().is_some_and(|drag| drag.source.inner() == source)
    }
    /// Writes what the app's own drag carries to another app that asked for it with `mime`.
    pub fn send_drag(&self, mime: &str, pipe: WritePipe) {
        let Some(drag) = &self.drag else {
            return;
        };
        let text = if mime == URI_LIST {
            drag.data.get_files().map(uri_list)
        } else if MIME_TYPES.contains(&mime) {
            drag.data.get_text().map(str::to_string)
        } else {
            None
        };
        if let Some(text) = text {
            write_in_background(pipe.into(), text);
        }
    }
    /// The app's drag from `source` ended: dropped and finished, or cancelled. Returns whether it was the drag's.
    pub fn drag_ended(&mut self, source: &WlDataSource) -> bool {
        let ours = self.is_drag_source(source);
        if ours {
            self.drag = None;
        }
        ours
    }
    /// The drag over the app's windows, from the seat's data device.
    fn drag_offer(&self) -> Option<DragOffer> {
        self.data_device.as_ref()?.data().drag_offer()
    }
}

/// The kinds of data a drag offers, from the types its source offers. An app's own drag offers what it carries.
fn offered_kinds(mimes: &[String]) -> Vec<DragKind> {
    let mut kinds = Vec::new();
    if mimes.iter().any(|mime| mime == URI_LIST) {
        kinds.push(DragKind::Files);
    }
    if pick_mime(mimes).is_some() {
        kinds.push(DragKind::Text);
    }
    kinds
}

/// The type to ask a drag's source for, to get `kind`.
fn mime_for(kind: DragKind, mimes: &[String]) -> Option<String> {
    match kind {
        DragKind::Text => pick_mime(mimes),
        DragKind::Files => mimes.iter().find(|mime| *mime == URI_LIST).cloned(),
        DragKind::Value(_) => {
            let own = value_mime();
            mimes.iter().find(|mime| **mime == own).cloned()
        }
    }
}

/// `paths` as a `text/uri-list`: `file://` URIs, percent-encoded, each ending with CRLF.
fn uri_list(paths: &[PathBuf]) -> String {
    let mut list = String::new();
    for path in paths {
        list.push_str("file://");
        for byte in path.as_os_str().as_bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => list.push(*byte as char),
                _ => list.push_str(&format!("%{byte:02X}")),
            }
        }
        list.push_str("\r\n");
    }
    list
}

/// The local files of a `text/uri-list`: its `file://` URIs on this host, decoded, leaving out comments and other
/// schemes.
fn parse_uri_list(list: &str) -> Vec<PathBuf> {
    list.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|uri| {
            let rest = uri.strip_prefix("file://")?;
            // The host is empty or localhost: a file on another host can't be opened as a path.
            let path = match rest.find('/')? {
                0 => rest,
                at if &rest[..at] == "localhost" => &rest[at..],
                _ => return None,
            };
            Some(PathBuf::from(std::ffi::OsString::from_vec(percent_decode(path)?)))
        })
        .collect()
}

/// Decodes `%XX` escapes. `None` if one is malformed.
fn percent_decode(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = std::str::from_utf8(bytes.get(index + 1..index + 3)?).ok()?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    Some(decoded)
}

/// What a drag's source sent as `mime`, as what the GUI takes.
fn drag_data(mime: &str, text: String) -> Option<DragData> {
    if mime == URI_LIST {
        Some(DragData::files(parse_uri_list(&text)))
    } else if MIME_TYPES.contains(&mime) {
        Some(DragData::text(text))
    } else {
        None
    }
}

impl<A: App> Runtime<A> {
    /// Starts the compositor's drag for each drag that started in a GUI.
    pub(crate) fn start_drags(&mut self) {
        let mut drags = Vec::new();
        for window in &mut self.state.windows {
            if let Some(data) = window.gui.take_platform_drag() {
                drags.push((window.wl_surface().clone(), data));
            }
        }
        for (origin, data) in drags {
            self.state.selections.borrow_mut().start_drag(&origin, data);
        }
    }
    /// The drag over a window moved to `(x, y)` in its surface's logical coordinates: tells the GUI, and tells the
    /// source which type the GUI accepts there, if any.
    fn drag_moved(&mut self, x: f64, y: f64) {
        let Some(over) = &self.state.drag_over else {
            return;
        };
        let id = over.window;
        let Some(offer) = self.state.selections.borrow().drag_offer() else {
            return;
        };
        let Some(window) = self.state.window_mut(id) else {
            return;
        };
        let point = PhysicalPoint::new((x * window.scale).round() as i32, (y * window.scale).round() as i32);
        let mime = window
            .gui
            .drag_motion(point)
            .and_then(|kind| offer.with_mime_types(|mimes| mime_for(kind, mimes)));
        accept(&offer, mime.clone());
        if let Some(over) = &mut self.state.drag_over {
            over.mime = mime;
        }
    }
}

/// Tells the source of `offer` whether `mime` is accepted where it is, as a copy.
fn accept(offer: &DragOffer, mime: Option<String>) {
    let action = if mime.is_some() {
        DndAction::Copy
    } else {
        DndAction::empty()
    };
    offer.accept_mime_type(offer.serial, mime);
    offer.set_actions(action, action);
}

impl<A: App> DataDeviceHandler for Runtime<A> {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice, x: f64, y: f64, surface: &WlSurface) {
        let Some(offer) = self.state.selections.borrow().drag_offer() else {
            return;
        };
        // Popups take no drops: they close when the pointer is grabbed anyway.
        let Some((id, None)) = self.state.find(surface) else {
            accept(&offer, None);
            return;
        };
        let kinds = match self.state.selections.borrow().own_drag() {
            Some(data) => data.kinds(),
            None => offer.with_mime_types(offered_kinds),
        };
        let Some(window) = self.state.window_mut(id) else {
            return;
        };
        window.gui.drag_enter(kinds);
        self.state.drag_over = Some(DragOver { window: id, mime: None });
        self.drag_moved(x, y);
    }
    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice, x: f64, y: f64) {
        self.drag_moved(x, y);
    }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {
        // After a drop the drag has ended already, and leaving changes nothing.
        if let Some(over) = self.state.drag_over.take()
            && let Some(window) = self.state.window_mut(over.window)
        {
            window.gui.drag_leave();
        }
    }
    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}
    fn drop_performed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {
        let Some(over) = self.state.drag_over.take() else {
            return;
        };
        let Some(offer) = self.state.selections.borrow().drag_offer() else {
            return;
        };
        let data = over.mime.as_ref().and_then(|mime| {
            let selections = self.state.selections.borrow();
            // The app's own drag gives its data directly: reading it through a pipe would wait for the app itself.
            if let Some(data) = selections.own_drag() {
                return Some(data.clone());
            }
            let text = read(&selections.conn, offer.receive(mime.clone()).ok()?)?;
            drag_data(mime, text)
        });
        if over.mime.is_some() {
            offer.finish();
        }
        offer.destroy();
        let Some(window) = self.state.window_mut(over.window) else {
            return;
        };
        match data {
            Some(data) => {
                let executor = window.gui.drag_drop(data);
                self.execute(over.window, executor);
            }
            None => window.gui.drag_leave(),
        }
    }
}

impl<A: App> DataOfferHandler for Runtime<A> {
    fn source_actions(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &mut DragOffer, _: DndAction) {}
    fn selected_action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &mut DragOffer, _: DndAction) {}
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn uri_lists_round_trip() {
        let paths = [PathBuf::from("/home/me/a file.txt"), PathBuf::from("/tmp/50%é")];
        let list = uri_list(&paths);
        assert_eq!(list, "file:///home/me/a%20file.txt\r\nfile:///tmp/50%25%C3%A9\r\n");
        assert_eq!(parse_uri_list(&list), paths);
        // Comments, other schemes and other hosts are left out; localhost is this host.
        let list = "# a comment\nhttps://example.com/a\nfile://elsewhere/b\nfile://localhost/c\n";
        assert_eq!(parse_uri_list(list), [Path::new("/c")]);
    }
}
