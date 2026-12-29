# The browser client

The browser client is the native client compiled to WebAssembly. Check layout and behaviour in the native client (`native-ui.md`), which is faster and has an accessibility tree. Use the browser for what differs there: code behind `capabilities()` or `unavailable/`, `crates/nerve-web`, pairing, touch and the phone layout, push and installing.

1. `cargo xtask check web` first: it finds most breakage without a browser.
2. With a QA server running, start `cargo xtask web --slot N` in the background with `ready` set to `pair=[A-Z0-9-]+`. An incremental build takes about 20 seconds. It serves on port 5272 + N and prints a link that fills in the server and the pairing code. The code works once, for a few minutes; `cargo xtask web --slot N pair` prints another.
3. Drive it with `agent-browser`, in a session of its own so you do not disturb another one:

   ```sh
   export AGENT_BROWSER_SESSION=nerve-qa
   agent-browser open "<link>"
   agent-browser find role button click --name Connect
   sleep 10                                              # the debug build is a 120 MB download
   agent-browser screenshot "$PWD/local/scratch/web.png"    # an absolute path
   agent-browser console                                 # "Desktop startup ready" means it runs
   agent-browser close
   ```

After pairing, the app is one canvas: `snapshot` shows a lone text box, so look at screenshots and click by coordinates (`agent-browser mouse move X Y`, `mouse down`, `mouse up`). For phones, set the viewport before opening the page (`agent-browser set viewport 390 844`). The browser renders in software, so do not measure speed there.

Headless Chrome cancels file dialogs at once. To choose files, first run `agent-browser eval 'HTMLInputElement.prototype.click = () => {}'`, click the attach button, then `agent-browser upload 'input[type=file]' FILE…`.

For the Android app, start the emulator with `-gpu host`: with `swiftshader_indirect` the window stays white.

Stop `cargo xtask web` when you finish; it leaves the QA server running.
