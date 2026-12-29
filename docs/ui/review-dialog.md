# Review dialog

Where the user trusts or declines configuration (`crates/nerve-app/src/views/review/`). Every reminder opens it on everything that waits.

- **The size does not follow the item.** With several items the dialog has a fixed height and only the part between header and footer scrolls, so Trust and Decline stay where they are. A single item keeps its natural height.
- **A list instead of arrows.** It shows what waits, which items can do something broad, and what was decided since the dialog opened. Windows narrower than 50rem and phones have no room for it and get arrows with "N of M".
- **Order:** after a decision or Not now, the next item that was neither decided nor skipped shows, going round to earlier ones. The dialog closes when there is none.
- **No accidental trust.** Because the buttons stay under the pointer, a decision within 350 ms of new content is ignored, and nothing can be decided while the next item loads. The previous item stays visible until then, and dims only when loading is slow.
- **"More below"** marks hidden content. Trust does not wait for scrolling to the end, which would teach people to scroll without reading.

Rejected: the narrow dialog at a fixed height for every window (shows one item at a time), and two columns for capabilities and files (scrolls least, but looks empty with short items and does not show what else waits).
