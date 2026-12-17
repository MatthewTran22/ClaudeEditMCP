# What edits cost in tokens

Measured from the logs. Prices are estimates at Anthropic's list prices on 17 December 2026 (Sonnet 5.5 / Opus 5.5), as if run on that model. "Without start-up" leaves out the 50,000 or so tokens every agent here loads before doing anything; a normal Claude chat loads a different amount.

| Job, from the 2 h 31 min stream | Agents | Rounds | Tokens | Without start-up | Estimated price |
|---|---|---|---|---|---|
| 5 plain clips | 1 | 12 | 108,000 | 60,000 | not worked out |
| 3 plain clips from the first hour | 1 | 7 to 9 | about 75,000 | about 27,000 | $0.11, start-up left out |
| 4 minute highlight video, 16 moments, effects, sounds, review | 5 | 76 | 732,000 | 455,000 | $4.50 / $9.00, everything included |

## The highlight video, by agent
| Agent | Rounds | Tokens | Used the editor's tools? |
|---|---|---|---|
| Story editor | 11 | 142,000 | Yes: reading, searching, pictures |
| Sound person | 19 | 117,000 | No |
| Video editor | 16 | 177,000 | No: 477 lines of its own code |
| Tough viewer | 9 | 125,000 | No |
| Finisher | 21 | 171,000 | No |

Only finding the moments used our editor. Everything that makes it look edited was done outside it.

## Not tested yet
One Claude against a crew on the same highlight video. Do it once the real app has zooms, sounds and text, since before that a normal chat cannot make this video at all.
Compare: tokens, time, founder's score without knowing which is which. Versions: one Claude; one Claude that reviews its own work once; the full crew.
