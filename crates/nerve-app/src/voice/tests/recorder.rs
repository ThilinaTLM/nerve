use super::*;

fn recorder() -> VoiceRecorder {
    let (open, _) = mpsc::channel();
    VoiceRecorder {
        shared: Arc::default(),
        _open: open,
    }
}

#[test]
fn a_lost_moment_of_sound_does_not_end_the_recording() {
    let recorder = recorder();
    for kind in [
        ErrorKind::Xrun,
        ErrorKind::DeviceChanged,
        ErrorKind::RealtimeDenied,
    ] {
        recorder.shared.stream_error(&kind.into());
    }
    assert!(!recorder.has_ended());
    assert!(recorder.stop().is_ok());
}

#[test]
fn a_lost_microphone_ends_the_recording() {
    let recorder = recorder();
    recorder
        .shared
        .stream_error(&ErrorKind::DeviceNotAvailable.into());
    assert!(recorder.has_ended());
    assert!(recorder.stop().is_err());
}

#[test]
fn stopping_before_the_microphone_is_open_records_nothing() {
    let recorder = recorder();
    assert!(recorder.elapsed().is_zero());
    assert!(recorder.stop().is_ok_and(|recording| recording.is_none()));
}
