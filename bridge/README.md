# Bridge

Claude on the web calls the bridge, and the bridge passes the call to the editor on that person's computer. Only commands, words and small pictures pass through.

- `bridge/`: the server
- `helper/`: stands in for the desktop app, and passes calls to the lab
- `protocol/`: the messages between them, explained in [PROTOCOL.md](PROTOCOL.md)

## Try it

Start the lab first (see `../lab/README.md`). Then, in this folder, each in its own terminal:

    cargo run -p bridge
    cargo run -p helper

The helper shows your personal link. Try it without Claude:

    cargo run -p helper --example ask -- <link>
    cargo run -p helper --example ask -- <link> execute "return status()"

Or with Claude Code on this computer: `claude mcp add --transport http bridge <link>`. Claude on the web cannot reach it yet, because it only listens on this computer.

Other commands:

    cargo run -p bridge -- people
    cargo run -p bridge -- add-credits <person> 10
    cargo run -p bridge -- check          does every ledger add up?
    cargo run -p bridge -- calls          the last 20 calls
    cargo run -p helper -- new-link       the old link stops working

Everything is kept in `data/`. `--help` shows the settings. Tests: `cargo test --workspace`.

## Where things are

- `bridge/src/who.rs`: who is who. Real sign-in (OAuth) goes here and nowhere else.
- `bridge/src/claude.rs`: the two tools, and slow work with job numbers.
- `bridge/src/computers.rs`: the connected computers, and every sentence Claude can say about them.
- `bridge/src/credits.rs`, `schema.sql`: the ledger.
- `helper/src/script.rs`, `videos.rs`: the helper runs a script once, then compares the clips in `project.json` from before and after, and asks for a permit for the new ones. No JavaScript of ours runs next to Claude's script, because that script can change JavaScript itself. The real app asks right where an export starts.

## How credits work

- A new clip costs 1, once its file is finished, also when the script waits for the export. Changing it is free, also making it again under the same name, and renaming a paid clip keeps its payment.
- Without credits the helper takes the new clips out again, and the result is one sentence. Other things the same script did stay (the old design undid the whole script, but it could be fooled).
- A permit for a job that is already charged is refused.
- A failed one costs nothing. After 60 minutes without news the credit comes back by itself.
- The video is made on the person's own computer, so someone who changes the app can skip paying. The bridge can only count what the app reports.

## Before it goes online

- **Sign-in.** Now whoever has the link can use that person's editor, and links end up in histories and logs. Until OAuth is there, the host must not log addresses.
- **https.** Put it behind a proxy that does https, set `BRIDGE_ADDRESS`, and turn on TLS for the helper (a feature of `tokio-tungstenite` and `reqwest`). `listen` in `bridge/src/lib.rs` only accepts this computer now.
- **Limits per visitor.** Anyone can ask for new people as often as they like, each with 3 free credits. Nothing limits guesses or calls per minute yet.
- **Selling.** A real page instead of example.com, and a payment that adds credits exactly once, also when the payment company repeats its message.
- **Care.** Backups of the database, a way to change its tables later, an alarm when it is down, and a decision on how long to keep the call log.
- **Real sign-in** also decides who may have 3 free credits, so people cannot make new ones for more.
- **Open choices.** Changing a paid clip is free, even into a completely different video, and delete plus make of a paid clip counts the same. Two computers: the newest wins only after the old one was silent for 30 s, otherwise Claude is told to close one. A helper that crashes between a script and its permit leaves videos unpaid. If a script opens another video, only clips whose file is older than the script count as old.
- **One machine only.** The open connections are in the memory of one program. Results of slow work are too, so they are lost when it restarts.
- **Privacy text.** Scripts and spoken words pass through our memory, though they are never written down.
