//! Helpers for the app's models (entities that hold state, not views).

/// Assigns `value` and returns whether it changed. A model notifies only
/// when one of its setters returns true.
#[must_use]
pub fn assign<T: PartialEq>(slot: &mut T, value: T) -> bool {
    let changed = *slot != value;
    if changed {
        *slot = value;
    }
    changed
}
