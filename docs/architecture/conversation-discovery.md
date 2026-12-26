# Conversation discovery

The conversation list answers which conversation this is, whether it needs the user and where its work went, through titles, sections and pull request or issue references.

## Titles

A **local title** is derived from the first prompt, without network access. An **AI title** is an opt-in request to a model the user picks; if it fails for any reason the local title stays.

- Only for new root conversations, once. A title does not change without the user's action.
- A manual rename wins: the AI title is applied only if nothing changed the title in the meantime.
- The prompt is shortened, with code blocks and likely secrets removed, and the answer is validated, not repaired.
- The server limits how many title requests run and wait, and how long each takes ([`titles.rs`](../../crates/nerve-server/src/adapters/titles.rs)). They are not agent runs.
- An image in the prompt becomes a marker character that the list draws as an icon.

## References

A reference links a conversation to a GitHub pull request or issue as `referenced` (the user's prompt pointed to it) or `created` (the conversation made it).

- One row per conversation and resource; `created` replaces `referenced`.
- `referenced` comes only from the user's own text, for `github.com` and the project's git remotes.
- `created` requires a successful `gh pr create` or `gh issue create` whose output holds the URL. A missing tag is better than a false one. A sub-agent's creation is also recorded on its root conversation.
- No GitHub call is made, so there is no live state. Deleting a conversation deletes its references.

## Sections and search

Each root conversation is in one section: **Pinned**, **Needs you** (a pending request, failure or interruption), then by the day of the last prompt. Order follows the last user message, so titles, status and agent output never move rows. Search runs in the client over the loaded summaries: references, status words and the title.

## Code

| Concern                          | Code                                                                                    |
| -------------------------------- | --------------------------------------------------------------------------------------- |
| Local title and AI title rules   | [`title/`](../../crates/nerve-core/src/conversations/title/mod.rs)                      |
| Applying titles                  | [`auto_title.rs`](../../crates/nerve-core/src/conversations/auto_title.rs)              |
| Title model and limits           | [`titles.rs`](../../crates/nerve-server/src/adapters/titles.rs)                         |
| Reference extraction             | [`references/`](../../crates/nerve-core/src/conversations/references/mod.rs)            |
| Sections, search and tags        | [`conversation_list.rs`](../../crates/nerve-app/src/conversation_list.rs)               |

See [status and summaries](conversation-state-and-attention.md#summaries-across-the-tree).
