//! The desktop's light or dark preference, from the XDG desktop portal.

use std::{sync::mpsc, time::Duration};

use calloop::channel::Sender;
use silica_gui::Variant;
use zbus::zvariant::OwnedValue;

use crate::runtime::Internal;

const NAMESPACE: &str = "org.freedesktop.appearance";
const KEY: &str = "color-scheme";

/// How long the app waits for the portal's answer before it opens its windows, so that a dark desktop doesn't first
/// see them light.
const FIRST_ANSWER_TIMEOUT: Duration = Duration::from_millis(250);

/// Starts following the desktop's preference on a thread of its own, which sends each change with `sender`. Returns
/// the preference now, if the portal answers in time: light if the desktop has no portal or no preference.
pub(crate) fn follow_color_scheme(sender: Sender<Internal>) -> Variant {
    let (first, first_answer) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("silica-portal".to_string())
        .spawn(move || {
            if let Err(error) = watch(&first, &sender) {
                log::info!("can't follow the desktop's color scheme: {error}");
            }
        });
    if spawned.is_err() {
        return Variant::Light;
    }
    first_answer
        .recv_timeout(FIRST_ANSWER_TIMEOUT)
        .unwrap_or(Variant::Light)
}

/// Reads the preference, sends it with `first`, then sends every change with `sender` until the app exits.
fn watch(first: &mpsc::Sender<Variant>, sender: &Sender<Internal>) -> zbus::Result<()> {
    let connection = zbus::blocking::Connection::session()?;
    let settings = zbus::blocking::Proxy::new(
        &connection,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
    )?;
    // Subscribed before reading, so that no change is missed in between.
    let changes = settings.receive_signal("SettingChanged")?;
    let value: OwnedValue = settings.call("ReadOne", &(NAMESPACE, KEY))?;
    let _ = first.send(variant(&value));
    for message in changes {
        let (namespace, key, value): (String, String, OwnedValue) = message.body().deserialize()?;
        if namespace == NAMESPACE && key == KEY && sender.send(Internal::Variant(variant(&value))).is_err() {
            break;
        }
    }
    Ok(())
}

/// The variant for a `color-scheme` value: 1 is dark, 2 light, and 0 no preference, which is light.
fn variant(value: &OwnedValue) -> Variant {
    match u32::try_from(value) {
        Ok(1) => Variant::Dark,
        _ => Variant::Light,
    }
}
