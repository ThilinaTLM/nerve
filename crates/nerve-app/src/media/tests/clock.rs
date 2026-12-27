use super::*;

#[test]
fn shows_the_latest_due_frame_and_drops_the_late_ones() {
    let pts = [0.0, 0.04, 0.08, 0.12];
    assert_eq!(due_frame(pts, -0.01), None);
    assert_eq!(due_frame(pts, 0.0), Some(0));
    assert_eq!(due_frame(pts, 0.05), Some(1));
    // Behind by three frames: jump to the newest due one.
    assert_eq!(due_frame(pts, 0.121), Some(3));
    assert_eq!(due_frame([], 1.0), None);
}

#[test]
fn wall_clock_pauses_and_seeks() {
    let mut clock = WallClock::new(5.);
    assert_eq!(clock.position(), 5.);
    clock.play();
    std::thread::sleep(std::time::Duration::from_millis(30));
    assert!(clock.position() > 5.02);
    clock.pause();
    let paused = clock.position();
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert_eq!(clock.position(), paused);
    clock.seek(1.);
    assert_eq!(clock.position(), 1.);
}

#[test]
fn time_text() {
    assert_eq!(format_time(75.4, 200.), "1:15");
    assert_eq!(format_time(75., 4000.), "0:01:15");
    assert_eq!(format_time(f64::NAN, 10.), "0:00");
}
