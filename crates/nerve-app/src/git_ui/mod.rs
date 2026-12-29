//! Git UI shared by the Git panel and the pull request views.

mod branch_dialog;
pub mod branch_model;
mod branch_picker;
mod branches;
pub mod issue_card;
pub mod item_card;
pub mod pr_card;
pub mod pr_menu;
pub mod pr_merge_dialog;

pub use branch_model::{PrHead, PrHeads};
pub use branch_picker::{BranchPicker, BranchPickerEvent};
