# Two tools against nine, measured 17 December

Same job for four fresh Claudes: 3 clips from the first hour of the stream. Start-up cost, the same for all, is left out. One small test, two tries each.

| | Rounds | New tokens | Reread | Wrote | Cost at Sonnet 5.5 prices |
|---|---|---|---|---|---|
| Nine tools, try 1 | 8 | 26.9k | 155k | 2.7k | $0.110 |
| Nine tools, try 2 | 7 | 26.2k | 128k | 2.4k | $0.103 |
| Two tools, try 1 | 9 | 28.1k | 161k | 3.2k | $0.118 |
| Two tools, try 2 | 8 | 25.7k | 136k | 2.8k | $0.106 |

**A tie.** With only 9 commands, search and execute saved nothing. No script failed. The transcript was the biggest cost either way. Cutting by first and last words is what brought rounds down, from 12 on the earlier 5 clip job.

What this means for the real app:
- Keep search and execute, the founder's decision: the app will have far more commands (lanes, images, sounds, zooms, text), and that is where others measured savings. This is expected, not proven, so measure again with the full set.
- The real saving is in the transcript. Give short ways to read: an overview first, then only the parts that matter. Save no tokens by hiding words Claude needs to judge a joke.
- Scripts should wait for slow work to finish by themselves. Every run wasted rounds asking "is it done yet".
- Status must be short: no file paths, only this job's clips, and a plain "finished".
- Return the final start and length of a clip when it is made.
- Warnings such as "this video already has words on screen" belong in the description of execute, or better, in the result. One run captioned a captioned video because the warning was only in search.
- Mark who is speaking where possible. Viewer messages and the streamer run together.
- "(loud)" did not help find jokes in a stream with constant music. Fix it or drop it.
- rquickjs worked for running scripts: time and memory limits held, and it builds with the gnu toolchain.
- Claude's directory prefers tools that only read to be separate from tools that change things, so keep search read-only.
