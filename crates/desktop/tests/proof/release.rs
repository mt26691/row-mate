//! What has to hold for the build that people get, whatever the slice.

use crate::app::{App, from_script, new_home};
use std::{fs, path::Path, time::Instant};

/// The driver reads this variable, so its name is in every program that has the driver, also where it refuses to start.
const MARKER: &[u8] = b"GPUI_KIT_DRIVER";

fn has_driver(binary: &Path) -> bool {
    let bytes = fs::read(binary).unwrap();
    bytes.windows(MARKER.len()).any(|part| part == MARKER)
}

#[test]
#[ignore = "run scripts/prove.sh"]
fn nobody_can_drive_the_release() {
    // Shows each time that the search finds a driver where there is one.
    assert!(has_driver(Path::new(env!("CARGO_BIN_EXE_tandem-desktop"))));

    let release = from_script("TANDEM_PROOF_RELEASE");
    assert!(
        !has_driver(&release),
        "THE RELEASE BINARY CONTAINS THE DRIVER. Any program of the same user could press its approval buttons."
    );
    let mut app = App::spawn(&new_home(), &release, |_| {});
    app.look();
    assert!(
        !app.driver().exists(),
        "the release opened the driver's socket"
    );
    assert!(!app.stderr().contains("driver"), "{}", app.stderr());
}

#[test]
#[ignore = "run scripts/prove.sh"]
fn the_release_starts() {
    let release = from_script("TANDEM_PROOF_RELEASE");
    let started = Instant::now();
    let mut app = App::spawn(&new_home(), &release, |_| {});
    let window = app.window();
    let opened = started.elapsed();
    app.wait("the first picture", || {
        let picture = crate::picture::Picture::of_window(&window);
        // The title bar, and the line below it.
        (picture.at(0, 20) != picture.at(0, 39)).then_some(())
    });
    println!(
        "Release: window after {} ms, first picture after {} ms.",
        opened.as_millis(),
        started.elapsed().as_millis()
    );
}
