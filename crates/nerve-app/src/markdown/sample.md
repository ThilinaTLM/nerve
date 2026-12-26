# Markdown sample

A paragraph with **strong text**, _emphasis_, _**both**_, ~~strikethrough~~ and `inline code`. It also has a [web link](https://example.com/docs), an autolink <https://nerve.dev>, and a [local file](/home/tlm/Projects/nerve/README.md:12) link.
A soft break stays on the line.  
A hard break starts a new one.

## Lists

- First item
- Second item with a longer line that wraps when the window is narrow, so the hanging indent shows
  - Nested item
    - Deeper item
  - Another nested item
- Third item

1. Ordered one
2. Ordered two
   1. Nested ordered
   2. Nested again
3. Ordered three

- [x] Done task
- [ ] Open task
- [ ] Another open task

### Quotes

> A quote with **bold** text.
>
> > A nested quote.
>
> Back in the first level.

---

## Table

| Tool | Status  |                         Notes |
| ---- | :-----: | ----------------------------: |
| read |  done   |                  Reads a file |
| bash | running | Runs a command in the project |
| edit | failed  |      `old_text` did not match |

| Column A                                                                           | Column B | Column C | Column D | Column E | Column F |
| ---------------------------------------------------------------------------------- | -------- | -------- | -------- | -------- | -------- |
| A very long cell that keeps going and going so the table is wider than the message | second   | third    | fourth   | fifth    | sixth    |
| short                                                                              | short    | short    | short    | short    | short    |

## Code

```rust
/// A function.
fn main() {
    let name = "nerve"; // greeting
    println!("hello, {name}! {}", 42);
}
```

```typescript
interface User {
  id: number;
  name?: string;
}
export async function load(id: number): Promise<User> {
  const res = await fetch(`/api/users/${id}`);
  return (await res.json()) as User;
}
```

```bash
set -euo pipefail
for f in *.rs; do echo "$f" | grep -c fn; done
```

```diff
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -1,3 +1,3 @@
 fn main() {
-    old();
+    new();
 }
```

```json
{ "name": "nerve", "version": 1, "tags": ["a", "b"], "ok": true, "none": null }
```

```python
def greet(name: str) -> str:
    return f"hello {name}"  # greeting
```

```yaml
name: nerve
steps:
  - run: cargo test
```

```mermaid
stateDiagram-v2
    [*] --> Starting: spawn / attach
    Starting --> Ready: socket open
    Ready --> Reconnecting: socket lost
    Reconnecting --> Ready
    Ready --> Restarting: daemon exited
    Restarting --> Starting: backoff
    Restarting --> Failed: 5 attempts
```

```
A fence without a language, with a very long line that needs to scroll horizontally because it is far wider than the message column ........................
```

![A screenshot of the app](https://example.com/shot.png)

Text after the image, ending the sample.
