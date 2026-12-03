//! A stand-in for `org.a11y.Bus` on a private session bus: tells AT-SPI clients the address of the accessibility bus
//! (the first argument), and that accessibility is enabled. Runs until killed.

use zbus::{blocking::connection, interface};

struct Bus(String);

#[interface(name = "org.a11y.Bus")]
impl Bus {
    fn get_address(&self) -> String {
        self.0.clone()
    }
}

struct Status;

#[interface(name = "org.a11y.Status")]
impl Status {
    #[zbus(property)]
    fn is_enabled(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn screen_reader_enabled(&self) -> bool {
        true
    }
}

fn main() -> zbus::Result<()> {
    let address = std::env::args()
        .nth(1)
        .expect("usage: a11ybus ACCESSIBILITY_BUS_ADDRESS");
    let _connection = connection::Builder::session()?
        .name("org.a11y.Bus")?
        .serve_at("/org/a11y/bus", Bus(address))?
        .serve_at("/org/a11y/bus", Status)?
        .build()?;
    loop {
        std::thread::park();
    }
}
