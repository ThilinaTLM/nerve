# Permission changes after the Rust release

Changes for **after** the first stable Rust release. The user approved the first three on 2026-12-25; the fourth was found during the migration and is not approved yet. They wait because the [Rust migration](rust-migration/README.md) must give the same permission decisions as the TypeScript server, so that every difference found by a comparison is a mistake. Each is its own pull request with a release note.

## 1. A hand-written rule covers one command only

**Today:** a rule that allows `git status*` also allows `git status && rm x`, because the pattern is matched against the whole command text.

**Change:** a command is split into its simple commands, as the approval card already does. An allow rule must match every one of them; a deny rule needs to match only one. A command that cannot be split safely (substitution, `eval`, unknown syntax) is not covered by an allow pattern and is asked about.

**Watch out for:** people may rely on wide patterns such as `cd * && pnpm *`. A pattern that itself contains an operator keeps matching the whole text. Show affected saved rules once after the update.

**Done when:** tests cover `&&`, `||`, `;`, `|`, a newline, `&`, subshells and substitution, for allow and deny.

## 2. Extensions cannot act without a permission check

**Today:** an extension method that writes but declares no permission check runs unchecked. The script scan also misses some calls: one after `a++ /`, and one through a `host` alias.

**Change:**

- A method that declares no check gets one from the host. It is rated by its declared effect, or as destructive when it declares none. The check names the extension and method.
- A script is rated destructive when the scan cannot resolve every host call: aliased or computed access to `host`, or source the scanner cannot parse with certainty. A real JavaScript parser replaces the regular-expression heuristics if that is simple to do.

**Watch out for:** scripts that run today through a narrow allow rule can be refused. Built-in extensions need a declared check on every method first.

**Done when:** a test extension with an undeclared write is asked about, both missed scripts are rated destructive, and every built-in method has a declared check.

## 3. `web_fetch` through a company proxy

**Today:** `web_fetch` resolves the address itself and refuses private ones, so it does not use `HTTPS_PROXY` and fails in networks where only the proxy reaches the internet.

**Change:** with a proxy set, the request goes through it. Nerve still refuses names and literal addresses that are clearly private, on every redirect too, and `NO_PROXY` hosts go direct with the full check.

**Less protection:** the proxy resolves the name, so Nerve cannot see that a public name points to a private address. The setting is therefore off by default and says so.

**Done when:** tests with a local proxy cover a public name, a private literal address, a redirect to one and `NO_PROXY`.

## 4. `read` checks the path it really opens (proposed)

**Today, in both servers:** when a path does not exist, `read` tries other spellings of it (curly quotes, other Unicode forms) after the permission check has looked at the path as written. If the other spelling is a symbolic link, it is followed without a check.

**Change:** find the spelling first, then check and open that path.

**Done when:** a link that only the other spelling reaches is checked like any other path outside the project.
