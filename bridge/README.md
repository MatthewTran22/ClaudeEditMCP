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
    cargo run -p bridge -- give-access <person> 30   access for 30 more days
    cargo run -p bridge -- end-access <person>
    cargo run -p bridge -- calls          the last 20 calls
    cargo run -p helper -- new-link       the old link stops working

Everything is kept in `data/`. `--help` shows the settings. Tests: `cargo test --workspace`.

## Where things are

- `bridge/src/who.rs`: who is who. Real sign-in (OAuth) goes here and nowhere else.
- `bridge/src/claude.rs`: the two tools, and slow work with job numbers.
- `bridge/src/computers.rs`: the connected computers, and every sentence Claude can say about them.
- `bridge/src/access.rs`, `schema.sql`: who has access, and which videos were allowed. Old databases with credits are moved over when opened.
- `helper/src/script.rs`, `videos.rs`: the helper runs a script once, then compares the clips in `project.json` from before and after, and asks for a permit for the new ones, named by the clip's name. No JavaScript of ours runs next to Claude's script, because that script can change JavaScript itself. The real app asks right where an export starts.

## How access works

- An account has access until a date, or it does not. With access every video is allowed. The bridge's own clock decides, never the computer's. Set it with `give-access` and `end-access` until a payment page does.
- Without access, `FREE_VIDEOS` (1) different edits may be exported. The same edit again is free, also after access ended. Looking, editing and previews never need a permit. A failed video does not use the free one.
- What an edit is, is up to the app: it sends a fingerprint of what the video is made of, without names. The bridge only compares fingerprints. The helper here can only use the clip's name.
- At most `MAX_COMPUTERS` (2) computers of one account are connected at once. A third is turned away (4004). With two connected, Claude is told to close one.
- A permit asked twice changes nothing. A job stays with its edit. A video that never reports stops counting after 60 minutes, and a late `finished` counts again.
- Tool descriptions may not talk about buying. The one sentence when access is missing names the page (`BRIDGE_ACCESS_PAGE`).

What cannot be stopped, because the video is made on the person's computer:

- A changed app that never asks, or asks with a new random edit each time, or says `failed` for videos it made.
- A new person for every free video: `POST /people` has no limit until real sign-in.
- A server clock that is set back (keep it on network time).
- Two people sharing one account: up to 2 computers, and the app cannot tell who is who.

## Before it goes online

- **Sign-in.** Now whoever has the link can use that person's editor, and links end up in histories and logs. Until OAuth is there, the host must not log addresses.
- **https.** Put it behind a proxy that does https, set `BRIDGE_ADDRESS`, and turn on TLS for the helper (a feature of `tokio-tungstenite` and `reqwest`). `listen` in `bridge/src/lib.rs` only accepts this computer now.
- **Limits per visitor.** Anyone can ask for new people as often as they like, each with a free video. Nothing limits guesses or calls per minute yet.
- **Selling.** A real page instead of example.com, and a payment that adds days exactly once, also when the payment company repeats its message (`give-access` adds days each time, so the payment must be recorded by its own id first).
- **Care.** Backups of the database, a way to change its tables later, an alarm when it is down, and a decision on how long to keep the call log.
- **Real sign-in** also decides who may have the free video, so people cannot make new accounts for more.
- **Open choices.** In the helper, changing a finished clip is free, even into a completely different video; the app fixes this by fingerprinting the edit. Two computers: the newest wins only after the old one was silent for 30 s, otherwise Claude is told to close one. A helper that crashes between a script and its permit leaves videos unpaid. If a script opens another video, only clips whose file is older than the script count as old.
- **One machine only.** The open connections are in the memory of one program. Results of slow work are too, so they are lost when it restarts.
- **Privacy text.** Scripts and spoken words pass through our memory, though they are never written down.
