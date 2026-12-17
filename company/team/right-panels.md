# Right panels engineer: notes

## Layout (`app/ui/panels/src/right`)
- `top.rs`: top bar, the Claude slot (a small bar: asking, working, result, failed).
- `say.rs`: pure rules for what the Claude slot says (`slot()`), tested natively.
- `windows.rs`: everything that floats: menus, kit `Window` dialogs (Export, Remove, Rename, Connect Claude, Finished, Bin), the take-back question, problems, and `AllowQuestion`.
- `kit.rs`: `Local` (open menu/window), `Frame` (wraps the kit's `Window`).
- Claude side: `app/crates/claude` (`lib.rs` `admit_at` is the gate, `door.rs` calls it for `search` and `execute`, `mcp.rs` is the address).

## The Allow question
- Gate: every MCP call goes through `Claude::admit_at`. A client is known by `mcp:<name it gives itself>`. Unknown means saved as not allowed, window shown, call waits 60 s (`ADMIT_WAIT`), then is refused ("nothing was run, nothing read or changed"). Don't allow removes the record and refuses the waiting calls.
- Window: `AllowQuestion` is a kit `Window` in the middle, shade above everything (`.allow .shade`, z 130). "Don't allow" is first in the footer because the kit puts focus on the first thing after the close button: Enter/Space means no. Esc and the X mean no.
- The question is a `Memo` on the first not-allowed connection, or Claude's progress events would rebuild the window and lose focus.
- Window is shown (`engine.window().show()`) on every call that has to wait, not only the first.
- On start, saved connections that were never allowed are dropped.
- Tests: `crates/claude/src/allow_tests.rs` (counting window), text test in `windows.rs`.

## Traps
- Identity is the self-declared client name. Anything on this computer calling itself an allowed name is allowed. Names like "test" are common, so an allowance from an earlier test run in the same home carries over.
- The secret in endpoint.json is checked only on `/do` (editor-do). `/mcp` does not check it, by design: Claude Code connects by plain address. Requiring it would break that connection.
- `ui/simple` (old page) still has its own Allow/No buttons in the bar.
- Kit `Window` focuses the first control after the close button. Never put a harmful default first.

## Open
- Not seen in a real page (no wasm bundle built). Look at it once in debug.
- Allowed connections can be seen and removed (Connect Claude window, Claude menu: Disconnect). No settings screen.
- Closing "Don't allow" forgets the client, so a retry asks again.
- One known failing test in worktrees: `slice_tests::the_two_guides_are_the_words_of_the_plan` (CRLF).
