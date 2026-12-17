# The bridge on Vercel, serverless

The founder decided on 17 December 2026: host the bridge on Vercel for now, as a serverless architecture. This replaces "one server that stays on" everywhere. Build it after the slices round is committed.

## What Vercel allows (their docs, read 17 December 2026)

| | |
|---|---|
| Rust | Runtime in beta, on all plans (`vercel_runtime` 2, with an axum feature) |
| One call | 300 s by default on every plan. Ours end within 220 s |
| Request body | 4.5 MB. Our largest is one `result` of 3 MB |
| WebSockets | Yes, but Rust is not on their list, and a connection ends when the function does |
| Memory between calls | None to rely on. Two requests of one person may reach two different instances |
| Waiting | Costs memory, not processor time |

So what must go: the WebSocket, everything kept in memory (`computers.rs`, the jobs in `claude.rs`), and the SQLite file.

## The shape

1. **Every request stands alone.** Any instance can answer any request. Nothing that matters lives only in memory.
2. **One Postgres database** holds people, computers, access, videos, open calls and their answers. Any Postgres will do: no provider's own features. `LISTEN/NOTIFY` wakes a waiting request, and a look every 2 seconds covers a lost wake-up. Connections are few and shared by an instance.
3. **The app asks, over plain HTTPS.** `POST /app/next` waits up to 50 seconds for work and returns it, then the app asks again. `POST /app/result`, `/app/permit`, `/app/finished` and so on are ordinary requests. Same message types as in `protocol`.
4. **The app asks less when nothing happens.** After a while without any work it waits longer between questions, and it is quick again as soon as work arrives. What this does to the first answer's speed must be measured.
5. **Claude's call:** check access and computers, write the call down, wait for the answer, return it. Longer than 220 seconds becomes a job that Claude asks about later, as now.
6. **MCP without sessions**, so no instance has to remember a Claude.
7. **A call is done once.** An instance that dies, a request sent twice or an answer that arrives late never runs a script twice. A call has one owner and one final state, set in one database statement.
8. **Answers do not stay.** The words and pictures of a call are removed once Claude has them, and after 30 minutes at the latest. Logs never hold them.
9. Regular cleaning happens during normal requests. Nothing depends on a program that keeps running.
10. The same code also runs as an ordinary local program for tests. There is one way of storing things, not two.

## Order

1. Storage and messages as above, all tests kept and rewritten, run locally with several instances at once, killed at bad moments.
2. The Vercel project files. A local build that shows it fits their runtime.
3. Sign-in with one public address.
4. Only after the founder says yes: accounts, the first upload, and a test from the real claude.ai.

## Not checked

- How many waiting requests one instance carries, and so what waiting costs.
- Whether the Rust runtime streams, which MCP answers may use. Plain JSON answers are the fallback.
- Whether the free plan may be used for something that is sold.
