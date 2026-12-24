//! `nerve-lab`: shows the mock chosen at build time (`build.rs`). Run it with
//! `pnpm gpui:lab <mock>`, which rebuilds and restarts on save.

include!(concat!(env!("OUT_DIR"), "/mock.rs"));

fn main() -> anyhow::Result<()> {
    nerve_lab::run(mock::mock())
}
