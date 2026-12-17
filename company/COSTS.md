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

## One Claude with the real app, 17 December
Same stream, a casual one-line request, Sonnet 5.5, only `search` and `execute`.

| | Five agents, own code | One Claude, our app |
|---|---|---|
| Tokens | 732,000 | 74,000 |
| Without start-up | 455,000 | 26,000 |
| Rounds | 76 | 12 |
| Time | 69 minutes | 1.8 minutes, plus 4.5 once for the words |
| Estimated price on Sonnet | $4.50 | $0.31 |
| Length | 4:02 | 3:42 |
| Moments | 16 | 9 |
| Failed scripts | | 0 |

Different models did the two (the crew ran on Fable), so this is not a pure comparison of one against many.

Weak spots of the one-Claude video: it read only about 15 of 151 minutes, so it missed the handbrake, the McDonald's landing and the push-the-plane joke. It left in lines that are not jokes ("Filtered", the fish on the flight), and it ends on a cut-off "Chat." The app let all of that pass. The outline shows word counts, not what is being talked about, so Claude had nothing to choose by.

## Not tested yet
One Claude against a crew on the same highlight video. Do it once the real app has zooms, sounds and text, since before that a normal chat cannot make this video at all.
Compare: tokens, time, founder's score without knowing which is which. Versions: one Claude; one Claude that reviews its own work once; the full crew.
