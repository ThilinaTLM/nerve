use super::*;

#[test]
fn an_idle_layer_fades_out_then_rests_hidden() {
    let ms = Duration::from_millis;
    assert_eq!(idle_opacity(true, None, false), (0., false));
    let (halfway, running) = idle_opacity(true, Some(ms(60)), false);
    assert!(running && halfway > 0. && halfway < 1.);
    assert_eq!(idle_opacity(true, Some(ms(500)), false), (0., false));
}

#[test]
fn activity_fades_it_back_in_and_reduced_motion_snaps() {
    let ms = Duration::from_millis;
    let (early, running) = idle_opacity(false, Some(ms(20)), false);
    assert!(running && early < 1.);
    assert_eq!(idle_opacity(false, Some(ms(500)), false), (1., false));
    assert_eq!(idle_opacity(true, Some(ms(10)), true), (0., false));
}
