use std::time::Duration;

use super::*;

const HEIGHT: f32 = 600.;
const TOP: (bool, bool) = (true, false);

#[test]
fn a_list_follows_a_finger_past_its_end_and_returns() {
    let start = Instant::now();
    let mut pull = Pull::default();
    assert!(pull.scroll(TouchPhase::Started, 40., TOP, HEIGHT, start));
    let (near, _) = pull.at(start, HEIGHT);
    assert!(pull.scroll(TouchPhase::Moved, 200., TOP, HEIGHT, start));
    let (far, _) = pull.at(start, HEIGHT);
    assert!(near > 15. && near < 40. && far > near && far < 240. * FOLLOW);

    pull.scroll(TouchPhase::Ended, 0., TOP, HEIGHT, start);
    // The rest of a fling does not hold it out there.
    let soon = start + Duration::from_millis(16);
    pull.scroll(TouchPhase::Moved, 30., TOP, HEIGHT, soon);
    let later = start + Duration::from_millis(100);
    assert!(pull.at(later, HEIGHT).0 < far);
    let end = start + Duration::from_secs(1);
    assert_eq!(pull.at(end, HEIGHT), (0., false));
}

#[test]
fn pulling_back_scrolls_only_once_the_end_is_reached() {
    let now = Instant::now();
    let mut pull = Pull::default();
    pull.scroll(TouchPhase::Started, 50., TOP, HEIGHT, now);
    assert!(pull.scroll(TouchPhase::Moved, -30., TOP, HEIGHT, now));
    assert!(pull.at(now, HEIGHT).0 > 0.);
    assert!(pull.scroll(TouchPhase::Moved, -30., TOP, HEIGHT, now));
    assert_eq!(pull.at(now, HEIGHT).0, 0.);
    assert!(!pull.scroll(TouchPhase::Moved, -30., TOP, HEIGHT, now));
}

#[test]
fn a_fling_bounces_once() {
    let start = Instant::now();
    let mut pull = Pull::default();
    let bottom = (false, true);
    pull.scroll(TouchPhase::Started, -20., (false, false), HEIGHT, start);
    pull.scroll(TouchPhase::Ended, 0., (false, false), HEIGHT, start);
    assert!(!pull.scroll(TouchPhase::Moved, -60., (false, false), HEIGHT, start));
    assert!(pull.scroll(TouchPhase::Moved, -60., bottom, HEIGHT, start));
    let peak = start + Duration::from_millis(70);
    let (by, moving) = pull.at(peak, HEIGHT);
    assert!(moving && by < -40. && by > -60., "{by}");
    let band = pull.band;
    pull.scroll(TouchPhase::Moved, -50., bottom, HEIGHT, peak);
    assert_eq!(pull.band, band);
}

#[test]
fn a_finger_catches_the_list_where_it_is() {
    for by in [3., 80., -200.] {
        assert!((follow(way(by, HEIGHT), HEIGHT) - by).abs() < 0.01);
    }
}
