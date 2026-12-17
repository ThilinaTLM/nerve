use super::{Containment, InspectionResult, TerminationMethod};

#[test]
fn preserves_unknown_boundary_containment() {
    let containment = Containment::from_boundary("future-containment".to_string());
    assert_eq!(containment.as_str(), "future-containment");
}

#[test]
fn keeps_stable_boundary_values() {
    assert_eq!(
        InspectionResult::alive().evidence.as_str(),
        "alive_verified"
    );
    assert_eq!(TerminationMethod::None.as_str(), "none");
}
