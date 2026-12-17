# Bridge and app: the messages

Version 2. The same messages as Rust types: `protocol/src/lib.rs`. A test compares this page with them.

The app opens one WebSocket to the bridge and keeps it open. The bridge never connects to a computer.

## Becoming a person

`POST /people`, no body. Once per person. Answer:

    {"person": "p_…", "helper_secret": "…", "link": "https://…/c/…/mcp"}

- `person`: an id, safe in logs.
- `helper_secret`: opens the app's side. Keep it on the computer, readable only by this user. Never show or log it.
- `link`: what the person pastes into Claude. Whoever has it can use their editor. The bridge keeps only hashes, so the app must save the link to show it again.

With `Authorization: Bearer <helper_secret>`:

- `POST /people/link` gives `{"link"}`. The old link stops at once.
- `POST /people/secret` gives `{"helper_secret"}`. The old secret stops at once and open connections close with 4002. If this answer gets lost, the person is locked out, so save it before doing anything else.

Wrong secret: status 401. Real sign-in will later replace `/people` and what goes in `Authorization`. The messages below stay.

## Connecting

`GET /app` as a WebSocket, with the same `Authorization` header. Every message is one JSON text with a `type`. Ignore fields and types you do not know. Never send the bridge a type it does not know: it closes with 4001.

1. Send `hello` within 10 seconds.
2. The bridge answers `welcome`, or `update_needed`.
3. The bridge sends a WebSocket ping every 20 seconds. Answer with a pong (most libraries do, as long as you keep reading). It hangs up after 50 seconds of silence. Hear nothing for 50 seconds yourself? Then connect again. A second computer of the same person may take over the place of one that has been silent for 30 seconds.
4. After a lost connection: wait 1 second, then 2, 4 and so on up to 30, each times a random 0.5 to 1.5. Start at 1 again after a `welcome`.

| Close code | Meaning | Do |
|---|---|---|
| 4000 | The same `computer_id` connected again | Stop. Do not reconnect |
| 4001 | A message was not understood | A bug. Reconnect slowly |
| 4002 | The secret was replaced | Reconnect only with the new secret |
| 4003 | Another computer of the same person connected while this one was silent for over 30 seconds | Reconnect slowly. If both are alive, Claude is told there are two computers |
| 4004 | The person already has 2 computers connected | Reconnect slowly, and tell the person to close the editor on another computer |
| other | | Reconnect |

Status 401 when connecting: do not retry with the same secret.

## From the app

```
{"type":"hello","protocol":2,"app_version":"0.1.0","computer_id":"3f…","computer_name":"Desk","tools":{"search":"Look up …","execute":"Edit the video …"}}
{"type":"tools","tools":{"search":"Look up …","execute":"Edit the video …"}}
{"type":"result","id":17,"outcome":"worked","parts":[{"type":"text","text":"5.9"},{"type":"picture","data":"<base64>","kind":"image/jpeg"}]}
{"type":"permit","jobs":[{"job":"b1f0…","edit":"9a41…"},{"job":"77c2…","edit":"c03d…"}]}
{"type":"finished","job":"b1f0…"}
{"type":"failed","job":"77c2…"}
{"type":"bye","reason":"closed"}
```

- `hello`: `computer_id` is random, made once per computer (1 to 100 letters), and stays the same after a restart. `computer_name` is shown to the person when two computers are connected. `tools` is what Claude reads about the two tools. Leave it out if not known yet, and send `tools` later.
- Descriptions: at most 10,000 bytes each. They may never mention buying, prices or payment; such a text is ignored and the saved one stays.
- `result`: exactly one per `call`, with the same `id`, on the same connection. After a reconnect the bridge no longer waits for old ones. `outcome` is one of:
  - `worked`
  - `failed`: the parts tell Claude what to fix
  - `editor_off`: parts are not used
  - `no_access`: the part is the `message` of the refused permit, unchanged
- `bye`: `closed` when the person quits, `sleep` when Windows says the computer goes to sleep. Without it Claude can only say "probably asleep or offline".

## From the bridge

```
{"type":"welcome","person":"p_…","access_until":1798000000,"free_left":1}
{"type":"update_needed","at_least":"0.2.0","message":"This version is too old …"}
{"type":"call","id":17,"tool":"execute","input":"return status()"}
{"type":"permit_answer","jobs":["b1f0…","77c2…"],"allowed":false,"message":"No videos were made because …"}
{"type":"settled","job":"b1f0…","state":"finished"}
```

- `welcome`: `access_until` is seconds since 1970, and left out when the account has no access. `free_left` is how many different edits the account may still export without access. Both are only for showing to the person: the bridge decides every permit itself, with its own clock.
- `update_needed`: stay connected, so Claude can tell the person. Calls and permits are not handled, but `finished` and `failed` still are.
- `call`: `tool` is `search` (only reads) or `execute`. `input` is the question or the script. Up to 4 can be open at once. The bridge never sends a call twice.
- Claude gets an answer within 220 seconds. If yours takes longer it becomes a job that Claude asks about later, and you notice nothing: just send `result` when done. After 30 minutes the bridge stops waiting.

## Access

An account has access until a date, or it does not. With access, every video is allowed. Without it the account may export `free_videos` different edits (1 by default), and an edit it has exported before is always allowed again. Searching, looking, changing and previews need no permit. At most 2 computers of one account may be connected at once.

1. Before making a video, choose a new random `job` per video (1 to 100 letters) and **write it to disk first**. `edit` (1 to 200 letters) is a fingerprint of what the video is made of: the clips, their sources and spans, effects and size. **Leave out names and everything else that the person can change without changing the picture**, or a new name makes the same edit look new. The same `edit` is the same video.
2. Send `permit` with all videos of the script, 10 at most. All are allowed or none. No answer in 20 seconds counts as no: make nothing, and send `failed` for them. Asking again for the same job and edit changes nothing, also after the video is finished.
3. `allowed: false`: make nothing and pass `message` on. It is the plain sentence for the person.
4. When the video file is complete: write that down, then send `finished`. Failed, cancelled or given up: `failed`.
5. Repeat it after every reconnect until `settled` comes for that job. Repeating changes nothing.

`state` in `settled`: `finished`, `given_back` (it failed, so it does not count as a used free video), `expired` (no news for 60 minutes, so it stopped counting; a late `finished` still counts, because the video exists), or `unknown` (no such permit). After any of these, stop repeating.

After a crash: look at each job that is still open on disk. Is the video there, send `finished`, else `failed`. Give up on a video well before the 60 minutes.

A job that failed or expired cannot be used again, and a job stays with its `edit`: asking for a job again with another `edit` is refused. Use a new job for a new try.

What the bridge cannot stop: a changed app that makes videos without asking, one that sends a new random `edit` every time or reports `failed` for videos it made, and a person who makes a new account (`POST /people`) for each free video. The video is made on the person's computer, so the bridge can only act on what the app tells it. Access dates are checked against the bridge's own clock, never a computer's, so setting the clock of a computer back changes nothing. Setting the clock of the bridge machine back would, so keep it on network time.

### Where the permit is asked

Do not count videos with code that runs after Claude's script in the same JavaScript world: the script can change that world (`Array.prototype.some = ...`) and make videos look free. Ask in native code, where an export starts. A stand-in that cannot do that, like `helper` here, compares the clips in the project file before and after the script and asks for the clips that are new.

- A finished clip that is renamed keeps its place: store the new name under the same job, or key clips by an id that a rename does not change. Do not forget a finished clip while it still exists.
- Waiting for an export inside a script does not make the video free: a clip with a new file counts as new.
- Without a permit the new clips must be taken out again. No answer at all is a no.

## Limits

| | |
|---|---|
| Script or question from Claude | 100,000 bytes |
| One `result`, as JSON | 3 MB. Check before sending |
| Any message | 4 MB, or the connection ends |
