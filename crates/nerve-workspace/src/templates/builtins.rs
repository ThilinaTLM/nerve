//! The templates Nerve ships. A template is usually one part of a longer prompt, so
//! "this" means the task the user describes around it. The texts say what the user
//! wants and where to stop, and leave the method to the model.

pub(super) const BUILTINS: [(&str, &str); 7] = [
    (
        "brainstorm",
        "Brainstorm this with me before you change any code. Compare a few approaches, recommend one, and wait for my decision.",
    ),
    (
        "debug",
        "Reproduce this and find the root cause before you fix it. Show me the evidence for the cause, and add a test that fails without the fix.",
    ),
    (
        "merge-with-pr",
        "Open a pull request for this, then watch its checks and fix what fails until they pass. Then merge it.",
    ),
    (
        "pr",
        "Open a pull request for this, then watch its checks and fix what fails until they pass. Do not merge it.",
    ),
    (
        "verify",
        "Try this the way a real user would, fix what is broken, and give me evidence I can judge without running anything or opening another tool: a screen recording or screenshots of anything visible, otherwise the real output or data. Say what each piece shows and what you could not verify.",
    ),
    (
        "wireframe",
        "First mock this up as a single self-contained HTML file with realistic content and working interactions. Wait for my feedback before you implement it.",
    ),
    (
        "worktree",
        "Do this in a separate Git worktree on a new branch and leave my current checkout untouched. Tell me the path when you finish.",
    ),
];
