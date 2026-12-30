# Review dialog

Where the user trusts or declines configuration (`crates/nerve-app/src/views/review/`). Every reminder opens it on everything that waits.

- **One dialog, one step per item.** Several items look like a single one. The header shows "N of M" between a back and a next button, left of the settings button.
- **The size does not change between steps.** With several items the dialog has a fixed height and only the part between header and footer scrolls, so the steps, Trust and Decline stay where they are. A single item keeps its natural height.
- **Order:** after a decision or Not now, the next item that was neither decided nor skipped shows, going round to earlier ones. The dialog closes when there is none.
- **No accidental trust.** Because the buttons stay under the pointer, a decision within 350 ms of new content is ignored, and nothing can be decided while the next item loads. The previous item stays visible until then, and dims only when loading is slow.
- **"More below"** marks hidden content. Trust does not wait for scrolling to the end, which would teach people to scroll without reading.

Rejected: a list of everything that waits beside the item (a second layout for the same task, and mostly empty space), a numbered button for every step (more than going through them needs), and two columns for capabilities and files (scrolls least, but looks empty with short items).
