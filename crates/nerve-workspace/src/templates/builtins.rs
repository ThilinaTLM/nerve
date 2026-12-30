//! The templates Nerve ships. A template is usually one part of a longer prompt, so
//! "this" means the task the user describes around it. The texts say what the user
//! wants and where to stop, and leave the method to the model.

pub(super) const BUILTINS: [(&str, &str); 7] = [
    (
        "brainstorm",
        "Let's brainstorm and plan this before any implementation. Look into the project first, then discuss it with me: explain what you found, compare the realistic approaches, and recommend one. Use the ask_user tool for decisions that are mine, with enough context for me to decide without looking things up. Finish with a plan that is ready to implement, and wait for my approval before you start.",
    ),
    (
        "debug",
        "Investigate this issue before you change any code. Reproduce it if you can and find the root cause. Then tell me what you observed, the evidence for the cause, what is still uncertain, and the fix you propose, if there is one. Wait for my approval before you implement it.",
    ),
    (
        "merge",
        "Open a pull request for this and watch its checks. If any fail, fix them and update the pull request until they all pass. Then merge it.",
    ),
    (
        "pr",
        "Open a pull request for this and watch its checks. If any fail, fix them and update the pull request until they all pass. Leave the merge to me.",
    ),
    (
        "verify",
        "Verify this by using it the way a real user would, and fix what is broken along the way. If something needs clarification or my approval, use the ask_user tool with enough context for me to decide. At the end, give me evidence that it works: screen recordings or screenshots for anything visible, otherwise real output or data. Say what each piece proves and what you could not verify.",
    ),
    (
        "wireframe",
        "Create a UI/UX mock of this as a self-contained HTML file, with realistic content and working interactions. If there is more than one good direction, show me the variations and recommend one. Refine it with my feedback until we agree on a final version that is ready to implement. Do not start the implementation before I approve it.",
    ),
    (
        "worktree",
        "Do this work in a separate Git worktree on a new branch, and leave my current checkout untouched.",
    ),
];
