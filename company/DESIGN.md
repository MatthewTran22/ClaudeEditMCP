# How the editor looks

For the engineers. The mock is `company/design/mock/index.html`: open it and add `#editing`, `#working`, `#review`, `#export` or `#empty` to the address. Pictures of each state (1440 x 900) sit beside it.

- **Lift the CSS** from the mock into the app. It is the source of truth for exact values.
- **Do not lift the JavaScript.** It fakes the data, redraws everything on each change, and will not hold 1,000 clips at 60 frames a second.
- Behaviour (keys, dragging, dropping, messages) is in `design/UX.md`. Where the two disagree on looks, this file wins. The differences are listed at the end.

## 1. Get these right first
1. **The timeline must look finished at every zoom.** No name is ever cut mid-letter, no row of blank blocks, no repeated file names. Rules in section 5.
2. **What Claude changed is yellow, and nothing else is.** A person must find every change without reading.
3. **The preview dominates.** Nothing overlays it except the handles, the captions and the empty message.
4. **Nothing shifts.** Hover, selection and Claude working never move or resize anything around them, apart from the chosen row in Changes, which opens.
5. **Crisp 1 px lines.** Round x positions of lines, ticks and joins to whole screen pixels, including at 125% and 150% Windows scaling.
6. **Text over gray stays readable.** `--text-3` is allowed on `--panel` and `--lane` only. On a chosen row (`--control`) it drops to 4.1:1, so use `--text-2`.

## 2. Variables

### Grays (neutral, no tint)
| Name | Value | Use |
|---|---|---|
| `--window` | #161616 | Around the picture, behind lanes, inside fields |
| `--panel` | #212121 | Side panels, top bar, tool rows, windows |
| `--lane` | #2a2a2a | Lanes, menus, a row under the mouse |
| `--control` | #3b3b3b | Buttons, chosen rows, outline of the empty picture |
| `--line` | #0d0d0d | 1 px between panels and lanes |
| `--rule` | #343434 | 1 px inside a panel |
| (pressed) | #4a4a4a | Button under the mouse, buttons on a chosen row |

### Text, with contrast on `--panel`
| Name | Value | Contrast | Use |
|---|---|---|---|
| `--text` | #ebebeb | 13.5 | Names, values, anything to act on |
| `--text-2` | #bdbdbd | 8.6 | Labels, quotes, lane names |
| `--text-3` | #9d9d9d | 5.9 | Times, disabled |

### Kinds of clip
| Kind | Fill | Text | Extra |
|---|---|---|---|
| Video | #45606c | #f0f4f5 | name strip #2e434d, wave #a9c2cc |
| Image | #a1622f | #ffffff | |
| Text | #bcb5a4 | #151411 | captions are quieter: #989283 |
| Sound | #2f6d56 | #f0f6f3 | wave #8fc4ad |
| Effect | #87404d | #ffffff | ramp line #c98792 |

### One meaning each
| Name | Value | Means |
|---|---|---|
| `--claude` | #ffd21f, text on it #1c1700 | Claude changed this, and it is not kept yet |
| `--playhead` | #45e3a8 | Where playback is: the line, and the word being spoken |
| `--select` | #f6f6f6 | Chosen |
| `--error` | #f0736b | Something failed or is missing |
| `--ink-line` | #161616 | 1 px edge that keeps yellow readable on light clips |

After **Keep all**, every yellow mark goes and Claude's cuts become ordinary gray wedges.

### Type
| Name | Value |
|---|---|
| `--ui` | Segoe UI Variable Small, then Segoe UI |
| `--num` | Bahnschrift, then Segoe UI. Times, lengths and values, with equal-width digits |
| `--size-l` 13 | Panel tabs, Words, current time, window titles |
| `--size` 12, line 16 | Everything else |
| `--size-s` 11 | Ruler, clip names, time column in Words |

Weights: 400, and 600 for the active tab, headings inside panels and Export. Bahnschrift sits 1 px higher than Segoe, so **numbers beside words move down 1 px**. All values in fields are weight 400 in `--text`.

### Shape
Corners 2 px, menus and windows 3 px. Shadows on menus and windows only. No gradients, no see-through panels.

### Layout
The small column applies below 1280 wide **or** below 820 high. Smallest window: 1100 x 700.

| Name | 1440 x 900 | 1100 x 700 |
|---|---|---|
| `--topbar` | 40 | 40 |
| `--left` / `--right` | 300 / 280 | 240 / 240 |
| `--upper-base` (panels and preview) | 495 | 355 |
| `--controls` (under the picture) | 40 | 36 |
| 16:9 picture | 780 x 439 | 546 x 307 |
| `--edits` / `--tools` / `--overview` / `--ruler` | 28 / 32 / 36 / 24 | 28 / 32 / 26 / 24 |
| `--names` (lane names) | 96 | 76 |
| captions / text / overlay / effects | 22 / 26 / 40 / 18 | 20 / 22 / 30 / 16 |
| main / music / sound effects | 72 / 32 / 26 | 51 / 26 / 22 |
| `--strip` / `--wave` in Main | 15 / 21 | 14 / 15 |
| `--slot` (Claude, when wide) | 440 | 300 |
| `--shot` (picture at a cut) | 84 x 47 | 66 x 37 |

Each lane has a 1 px line under it. All seven lanes fit exactly in the small window, so adding one pixel anywhere above them hides the last lane. Spare height goes to Main, up to 120 px more.

## 3. Buttons and fields
| Part | Size | States |
|---|---|---|
| Quiet button `.b` | 24 high, 7 px sides | hover `--control`; pressed-in `--control`; disabled `--text-3`, no fill |
| Icon button `.b.icon` | 26 x 24 | same. Always has a name and key on hover |
| Button with a face `.b.box` | 24 high, 10 px sides | `--control`, hover #4a4a4a |
| Main button `.b.main` | 24 high, 14 px sides | #e4e4e4 with #141414 text, hover #ffffff, disabled `--lane`. **Only Export**, in the top bar and in its window |
| Row button `.act` | 20 high | #4a4a4a, hover #5a5a5a, pressed-in #dcdcdc with dark text |
| Link `.b.link` | 20 high | underlined, only in one-line messages (**Undo**) |
| Value field `.value` | 20 high, 50 wide | `--window`; hover 1 px #555; typing 1 px #8a8a8a |
| Text field `.field` | 24 high | 1 px `--rule`; typing 1 px #8a8a8a |
| Drop-down | 22 high | our own `down` icon 3 px from the right, never the system arrow |
| Choice of 2 to 4 | 22 high | one `--window` strip, chosen part `--control` |
| Slider | 16 high, 2 px track | left part `--text-2`, rest #545454, handle 7 x 14 |
| Tick box | 14 x 14 | outline #8a8a8a; ticked #dcdcdc with a dark tick |

- Keyboard focus: 1 px `--select` outline, inside the edge, only when reached by keyboard.
- A details row is 26 high: label 82, slider, value 50 (70 and 46 in the small window).
- Write units tight to symbols and loose to letters: `37%`, `0°`, `1.25x`, `6.2 s`.

## 4. Panels

### Top bar
Project name, undo, redo, History | Claude | Saved, Export. In the small window History is an icon and "Saved" is hidden. History is disabled until there is something to undo.

**Claude slot**, always centred:

| State | Looks |
|---|---|
| Not connected, connected, paused | Only as wide as its words, no box, gray mark, `--text-2` |
| Working | Wide, `--window` box, 12 px spinner, **Stop**. The mark is white until there is a change, then yellow. "Claude is searching words. 7 changes so far" |
| Result | Wide, yellow mark, "Claude made 25 changes. 7:40 is now 2:06", **Review**, **Undo all** |

### Left: Media, Words, Text, Effects
- Tabs 32 high; the chosen one is bold with a 2 px `--text` line.
- Media rows are 48 high: picture 62 x 35, name, one gray line, and a tick with how often it is used. Keep the gray line short enough for 240 px: "Words 62%".
- Words: time column 52, 13 px text on 18 px lines. The line being spoken has a `--lane` background and its word has a 2 px `--playhead` underline. The time itself never turns green.
- A cut line says "cut" in `--text-2`, with the yellow mark in front if Claude did it, and its words struck through. **Bring back** appears on hover.
- Background work is one 24 px row at the bottom with a 1 px progress line on its top edge.

### Right: Details
A 4 px stripe in the kind's color, name, times, then groups with a 1 px `--rule` between. A chosen cut shows the two pictures that meet (below), the reason, any warning, and the words removed.

### Right: Changes
1. **Play changes** and **Show before**.
2. **This edit 22**, **Other edits 3**, and the length before and after (large window only).
3. **Check these 3**: anything Claude is unsure of, choppy places first.
4. **The rest**, in time order.
5. **Undo all**, **Keep all**, fixed at the bottom.

**A row is 38 high**, two 16 px lines, time column 38.

| Line | Says |
|---|---|
| 1 | What and why: "Cut 4.6 s, repeats herself", "Pause shortened, 1.6 s to 0.4 s", "Added boom.wav" |
| 2, normally | The words: cut words in quotes, `After "..."` for a pause, `At "..."` for something added. `--text-2` |
| 2, if unsure | 14 px outlined triangle and the warning in `--text`: "May lose the joke" |

- Never put the warning on line 1. "Cut 4.6 s, loses the joke" reads as if that was the reason.
- Click plays the change, from 2 s before to 2 s after. Up and Down choose without playing.
- Hover: `--lane` background, a play icon under the time, and **Bring back** or **Undo this** at the right of line 2.
- Chosen: `--control` background and a 3 px yellow bar at the left. If it is a cut, the row opens to 89 high.
- Undone: line 1 struck through in `--text-3`, line 2 "Brought back", button **Cut again**.

**The two pictures at a cut** (`.join`): the last picture before and the first one after, side by side, 2 px apart, with the removed length in a yellow flag over the seam. It lets a person judge a jump without playing it. **Hide jump** zooms the second piece by 8%; pressed again, it undoes that. At the start or end of the edit, the missing side reads "Start" or "End".

**Choppy places**: three or more joins with less than 4.5 s between each make one row, "3 cuts close together / May feel choppy". Clicking it zooms the timeline to them. 4.5 s is a starting guess: tune it on real edits.

## 5. Timeline

### Rows above the lanes
- **Edit tabs**: name, yellow mark with the number of changes, length.
- **Tools**: Split keeps its word at every size. Delete and Snap lose theirs in the small window.
- **Overview**: gray wave of the whole edit, a tick at each join, a yellow tick at each Claude change, a white box around the part in view.
- **Ruler**: labels at least 80 px apart.
- **Playhead**: 1 px line through ruler and lanes, with an 11 x 12 head in the ruler.

### Clip names: one rule for all
| Case | Show |
|---|---|
| Fits | The whole name |
| Does not fit, at least 34 px free | Name ending in an ellipsis |
| Clip under 60 px (or any effect) and there is room to its right | Whole name in the lane beside it, 11 px `--text-2`, 5 px away |
| Nothing fits | No name; it is in the tooltip |

- Leave out the file extension on overlays and sounds.
- A chosen clip keeps 10 px free at the right for its handle.
- Text keeps to the part of a clip that is in view when its start is scrolled away.

### Each kind
- **Main**: name strip, small pictures, wave. The file name appears only on the first clip in view with room for it, and again when the source changes. Every other clip shows the first words spoken in it; with no speech, its length. Skip a leftover single word that ends a sentence.
- **Overlay**: picture at the left, up to 55% of the clip. If the name does not fit, the picture drops to 40%. If fewer than 5 letters would fit, the picture fills the clip except 3 px of color at the bottom, with no name.
- **Captions**: text only from 60 px wide, always with an ellipsis. When the average caption in view is under 48 px, draw one quiet band instead: 8 px high, centred, 60% strength, with gaps where nobody speaks. Each caption under the band can still be clicked; it shows on hover and when chosen.
- **Sound**: the wave is the file's own loudness at 80% of the free height, in solid 1 px columns. Music stands on the bottom edge under its name; sound effects are mirrored around the middle. **The wave never changes with volume.** Volume is a 1 px white line with a 1 px dark line under it, 100% halfway up, sloping at fades. On sound effects the line shows only when chosen or faded.
- **Effect**: a thin line with the shape of the movement.

### Claude's marks
- **Added or changed clip**: a solid yellow tab at the top left, 10 wide and `--strip` high, plus a 3 px bar along the top. Both have a 1 px `--ink-line` edge below, and the tab one at its right. The name starts 15 px in. Under 24 px wide: no name inside.
- **Cut**: a yellow flag with the removed length, slanted at the right, `--strip` high. Under 44 px of room: a plain 10 px wedge.
- **Cut, chosen**: stays yellow, loses its slant, gets a 2 px white outline. It never turns white.
- **Cut by hand**: an 11 px gray wedge.
- **Joins within 12 px of each other**: one box with the count, yellow if any of them is Claude's.

### States of a clip
| State | Looks |
|---|---|
| Chosen | 2 px `--select` outline with a thin dark line inside, and a 2 x 12 handle 4 px from each edge |
| Dragged | 75% strength |
| Lane hidden or muted | 35% strength |
| Gap in Main | Dark with thin diagonal lines, "Gap 3.2s" |
| File missing | Dark red diagonal lines |

Rows that do not fit scroll, with a 6 px bar (#6a6a6a) that takes no room when everything fits. Main stays in view.

## 6. Empty project
- The picture area has a 1 px `--control` outline, and in the middle: **Drop a video here**, "Video, pictures or sound. Ctrl+V pastes.", **Add files**.
- Main shows one dashed outline, 320 wide from 0:00: "Your video goes here". It is the only lane hint outside dragging.
- No overview row. Play, join, History, Split and Export are disabled.

## 7. Windows and menus
- Window: 480 wide, 36 px title row, 1 px lines, rows 32 high, buttons at the bottom right. The app behind is darkened by 45%.
- Menu: rows 26 high, at least 200 wide, keys at the right in `--text-2`, hover #4a4a4a.
- The export window is final. Do not add to it.

## 8. Icons
Drawn by us in the mock (`ICON`): 16 px grid, 1.3 px line, square ends, `currentColor`. Solid shapes only for play, pause, joins and the side that stays.
- **Remove left / right of the playhead**: the playhead line, a solid block on the side that stays, a dashed outline on the side that goes. They must not look like Split.
- **Claude's mark** is a plain downward wedge, like the cut marks. Never Anthropic's logo or a star.
- Do not add an icon library: the weights will not match.

## 9. Motion
Nothing moves by itself. Claude never moves the playhead, the view or the selection.

| What | How |
|---|---|
| Hover, press, choosing, switching tabs, opening a row or a menu | Instant |
| Clips making room during a drag | 90 ms, slowing at the end |
| Zooming with buttons or keys | 120 ms, around the playhead |
| Zooming or scrolling with the wheel, dragging | Follows the hand, no smoothing |
| Spinner while Claude works | One turn in 0.9 s, 4 s when Windows animations are off |

Only the spinner is built in the mock. The two timed movements are for the app. With Windows animations off, they are instant.

## 10. Not settled
- **Captions at the opening zoom** show as a band, because five-word captions are about 40 px there. Words on the lane appear after zooming in a step or two.
- **Sound effects under 24 px** are mostly yellow tab, so their wave cannot be read until zoomed in.
- **Music has only 15 px** (12 in the small window) for its wave and volume line.
- **Hide jump** is offered on every cut. The app should offer it only when the two pictures are alike.
- **The waves of the sound files are made up** in the mock. Check them against real files.
- **Hover, dragging and menus** were not looked at by eye after the last round.
- **1440 x 900 and 1100 x 700** are the only sizes looked at, at 100% scaling.

## 11. Where this replaces UX.md
- Small window: upper part 355 high (was 371), overview 26 (was 36), Main 51 (was 56). Seven lanes fit; they no longer need scrolling.
- The empty Main lane has a hint outside dragging.
- Changes rows play on click, and warnings are apart from reasons.
- Split keeps its word in the small window.
- The Claude slot is wide only while working or showing a result.
