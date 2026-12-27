use super::*;

const MS: fn(u64) -> Duration = Duration::from_millis;

/// Runs to the end at one frame per `frame` ms: the distance and the time.
fn run(glide: &mut Glide, mut now: Instant, frame: u64) -> (f32, u64) {
    let (mut sum, mut elapsed) = (0., 0);
    while glide.active() {
        sum += glide.step(now, 0.5);
        now += MS(frame);
        elapsed += frame;
        assert!(elapsed < 1000, "never ends");
    }
    (sum, elapsed)
}

#[test]
fn covers_the_whole_distance_in_a_similar_time_at_any_frame_rate() {
    for frame in [4, 8, 16, 33] {
        let mut glide = Glide::default();
        glide.push(60.);
        let (sum, elapsed) = run(&mut glide, Instant::now(), frame);
        assert!((sum - 60.).abs() < 0.01, "{sum}");
        assert!((150..=260).contains(&elapsed), "{elapsed} ms");
    }
}

#[test]
fn moves_in_the_first_frame() {
    let mut glide = Glide::default();
    glide.push(60.);
    assert!(glide.step(Instant::now(), 0.5) > 5.);
}

#[test]
fn steps_add_up_and_turning_around_drops_the_rest() {
    let now = Instant::now();
    let mut glide = Glide::default();
    glide.push(60.);
    glide.push(60.);
    let done = glide.step(now, 0.5);
    glide.push(-30.);
    let (sum, _) = run(&mut glide, now + MS(16), 16);
    assert!(done > 0.);
    assert!((sum + 30.).abs() < 0.01, "{sum}");
}
