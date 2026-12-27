//! The isolated reader as its own program, for the tests of its parent.

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Some(input) = std::env::args().nth(1) {
        nerve_git::git::read::run_reader_child(input).await;
    }
}
