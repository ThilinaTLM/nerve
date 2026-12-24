use super::*;

fn frame(pts: f64) -> VideoFrame {
    VideoFrame {
        pts,
        bgra: Vec::new(),
    }
}

#[test]
fn queue_drops_late_frames_and_holds_future_ones() {
    let q = FrameQueue::new();
    for pts in [0.0, 0.04, 0.08, 0.12] {
        assert!(q.push(frame(pts)));
    }
    assert!(q.take_due(-1., false).is_none());
    // At 0.09 frames 0.0 and 0.04 are late; 0.08 is shown.
    assert_eq!(q.take_due(0.09, false).unwrap().pts, 0.08);
    assert!(q.take_due(0.09, false).is_none());
    // A forced take (poster, first frame after a seek) ignores the clock.
    assert_eq!(q.take_due(0.0, true).unwrap().pts, 0.12);
}

#[test]
fn a_full_queue_blocks_the_producer_until_the_consumer_takes() {
    let q = FrameQueue::new();
    for i in 0..QUEUE_FRAMES {
        assert!(q.push(frame(i as f64)));
    }
    let producer = {
        let q = q.clone();
        std::thread::spawn(move || q.push(frame(99.)))
    };
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert!(!producer.is_finished(), "push should block when full");
    q.take_due(2.5, false);
    assert!(producer.join().unwrap());
}

#[test]
fn abandoning_releases_a_blocked_producer() {
    let q = FrameQueue::new();
    for i in 0..QUEUE_FRAMES {
        q.push(frame(i as f64));
    }
    let producer = {
        let q = q.clone();
        std::thread::spawn(move || q.push(frame(99.)))
    };
    std::thread::sleep(std::time::Duration::from_millis(30));
    q.abandon();
    assert!(!producer.join().unwrap());
}

#[test]
fn decode_size_fits_the_view_and_never_upscales() {
    assert_eq!(fit_size((1280, 720), (640., 640.)), (640, 360));
    assert_eq!(fit_size((1280, 720), (4000., 3000.)), (1280, 720));
    assert_eq!(fit_size((720, 1280), (900., 450.)), (252, 450));
}
