//! Progress bars: the bar's length, clamping, and what assistive technology reads.

use super::*;
use crate::accessibility::{access_id, accesskit::Role};

#[test]
fn bar_fills_the_track_from_its_start() {
    let mut gui = test_gui();
    let bar = ProgressBar::builder("Download").build(&mut gui);
    let track = PhysicalRect::new(PhysicalPoint::new(10, 20), PhysicalSize::new(200, 28));
    let mut rect = |value: f64| {
        bar.set_value(&mut gui, value);
        gui.get_widget(bar).unwrap().bar_rect(track)
    };
    assert_eq!(rect(0.0), None);
    assert_eq!(
        rect(0.5),
        Some(PhysicalRect::new(track.origin, PhysicalSize::new(100, 28)))
    );
    assert_eq!(rect(1.0), Some(track));
    // A little progress is drawn as long as the track is tall, so the bar's rounded ends keep their shape.
    assert_eq!(
        rect(0.01),
        Some(PhysicalRect::new(track.origin, PhysicalSize::new(28, 28)))
    );
}

#[test]
fn value_is_clamped() {
    let mut gui = test_gui();
    let bar = ProgressBar::builder("Download").value(2.0).build(&mut gui);
    assert_eq!(bar.value(&gui), 1.0);
    bar.set_value(&mut gui, -1.0);
    assert_eq!(bar.value(&gui), 0.0);
}

#[test]
fn assistive_technology_reads_a_percentage() {
    let mut gui = test_gui();
    let bar = ProgressBar::builder("Download").value(0.425).build(&mut gui);
    gui.set_root(bar);
    gui.layout();
    let update = gui.accessibility_tree();
    let node = update
        .nodes
        .iter()
        .find(|(id, _)| *id == access_id(bar.into()))
        .map(|(_, node)| node)
        .unwrap();
    assert_eq!(
        (node.role(), node.label(), node.numeric_value(), node.value()),
        (Role::ProgressIndicator, Some("Download"), Some(43.0), Some("43%"))
    );
    assert!(!gui.get_widget(bar).unwrap().focusable());
}
