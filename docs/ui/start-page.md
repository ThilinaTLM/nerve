# Start page

What the centre shows while no tab is open (`crates/nerve-app/src/views/launchpad.rs`): the project, one **New conversation** button and up to five recent conversations as cards.

- **One button, no choice of profile.** A new conversation starts with the project's default profile. The page used to offer Coding, Planning, Lead and Forge; the last three were seldom started from there, and the composer's profile control offers them all.
- **Recent means last prompted**, as in the Conversations panel's dates, without its pins and sections. The page has no search and no "show all", because the panel does both.
- A card has a title of up to two lines, the state in words and the age. The full title is in the tooltip.
- **Configuration that waits for review** shows as one line under the button, only while something waits. It opens the review dialog, as every other reminder of it does; the dialog's gear leads to the item's settings page. It counts the same items as the marker over a conversation: the user's and the project's.
- Without conversations the list is left out. Without a project the button is **Open folder**.

Two richer layouts were rejected: a project home with actions beside a "Needs you" list, and a list with a preview of the last reply.
