//! macOS: makes the always-on virtual display (ADR 0079), resizes it and reports what
//! another process sees. `cargo run -p capture --example always_on [hold|find]`.

#[cfg(target_os = "macos")]
fn main() {
    use capture::virtual_display::{VirtualDisplay, always_on};
    use std::time::Duration;
    let width = |id| {
        capture::displays()
            .unwrap()
            .into_iter()
            .find(|d| d.id == id)
            .map(|d| (d.width, d.height))
    };
    if std::env::args().nth(1).as_deref() == Some("find") {
        println!(
            "always-on display: {:?}",
            always_on().map(|id| (id, width(id)))
        );
        return;
    }
    let screen = VirtualDisplay::create_always_on((1600, 900)).expect("display");
    println!("made {} at {:?}", screen.id(), width(screen.id()));
    std::thread::sleep(Duration::from_secs(2));
    screen.set_size((2560, 1440)).expect("resize");
    std::thread::sleep(Duration::from_secs(2));
    println!("resized: {:?}", width(screen.id()));
    std::thread::sleep(Duration::from_secs(6));
}

#[cfg(not(target_os = "macos"))]
fn main() {}
