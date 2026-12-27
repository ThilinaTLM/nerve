---
status: blocked
area: permissions, extensions
---

# Permission changes after the Rust release

Three gaps in the permission checks. Blocked until the first stable Rust release is out. The user approved items 1 and 2; item 3 is not agreed yet. Each is its own pull request with a release note.

## 1. A hand-written rule covers one command only

**Today:** a rule that allows `git status*` also allows `git status && rm x`, because the pattern is matched against the whole command text (`crates/nerve-tools/src/policy/evaluate.rs`). For the same reason a deny rule for `rm *` misses `git status && rm x`. Rules that Nerve suggests on an approval card match the exact command and are not affected.

**Change:** a command is split into its simple commands, as the approval card already does. An allow rule must match every one of them; a deny rule needs to match only one. A command that cannot be split safely (substitution, `eval`, unknown syntax) is not covered by an allow pattern and is asked about.

**Watch out for:** people may rely on wide patterns such as `cd * && pnpm *`. A pattern that itself contains an operator keeps matching the whole text. Show affected saved rules once after the update.

**Done when:** tests cover `&&`, `||`, `;`, `|`, a newline, `&`, subshells and substitution, for allow and deny.

## 2. Extensions cannot act without a permission check

**Today:** an extension method that writes but declares no permission check runs unchecked. The script scan also misses some calls: one after `a++ /`, and one through a `host` alias (`crates/nerve-extensions/src/script/`; check both again first, the first may be fixed).

**Change:**

- A method that declares no check gets one from the host. It is rated by its declared effect, or as destructive when it declares none. The check names the extension and method.
- A script is rated destructive when the scan cannot resolve every host call: aliased or computed access to `host`, or source the scanner cannot parse with certainty. A real JavaScript parser replaces the regular-expression heuristics if that is simple to do.

**Watch out for:** scripts that run today through a narrow allow rule can be refused. Built-in extensions need a declared check on every method first.

**Done when:** a test extension with an undeclared write is asked about, both missed scripts are rated destructive, and every built-in method has a declared check.

## 3. `read` checks the path it really opens (not agreed yet)

**Today:** when a path does not exist, `read` tries other spellings of it (curly quotes, other Unicode forms) after the permission check has looked at the path as written. If the other spelling is a symbolic link, it is followed without a check.

**Change:** find the spelling first, then check and open that path.

**Done when:** a link that only the other spelling reaches is checked like any other path outside the project.

## Tasks

Each is done when its section's "Done when" holds.

- [ ] Item 1: rules for commands
- [ ] Item 2: extensions and scripts
- [ ] Item 3: `read`, once the user agrees
