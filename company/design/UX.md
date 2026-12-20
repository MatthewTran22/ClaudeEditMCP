# Editor: how it looks and behaves

For the UI designers and engineers. PRODUCT_DECISIONS.md wins over this; this wins over the earlier specification. Text in **bold** is the exact wording on screen. Nothing here has been built or tested yet.

## 1. Rules
1. The preview and the timeline get the space. Everything else is a narrow panel.
2. Nothing moves by itself: no panel slides in, no bar pushes the layout, Claude never moves the person's view or playhead.
3. Every action works by hand. Claude is never the only way.
4. Nothing waits. Words, sound waves and small pictures fill in behind.
5. Say a thing once, in plain words. No welcome tour, no tips that pop up.
6. Color means something or it is not there (section 10).

**Names.** A *project* holds files and one or more *edits*. An *edit* is one finished video with its own timeline. A *clip* is one piece on a timeline.

## 2. Layout
Sizes are the inside of the window, without the Windows title bar. Panels are separated by 1 px lines, not gaps or boxes.

```
+--------------------------------------------------------------------------+
| Project name v  Undo Redo History |      Claude slot      | Saved  Export |
+---------------+------------------------------------------+---------------+
| Media  Words  |                                          | Details       |
| Text  Effects |                 Preview                  | Changes 23    |
|               |                                          |               |
| (list)        |                                          | (controls)    |
|               +------------------------------------------+               |
| background job| 0:12:04.50 / 2:31:08   |< Play >|   Shape | Vol | Full   |
+---------------+------------------------------------------+---------------+
| Stream  | Kitchen fire 0:48 | Wrong door 0:31 |  +                        |  edits
| Split Delete | Snap                              Zoom  - ---o---- +  Fit  |  tools
| overview: the whole edit, with a box around the part in view             |
| ruler                                                                    |
| Captions | Text | Overlay | Effects | Main | Music | Sound effects       |  lanes
+--------------------------------------------------------------------------+
```

| Part | 1440 x 900 | 1100 x 700 |
|---|---|---|
| Top bar | 1440 x 40 | 1100 x 40 |
| Left panel | 300 x 495 | 240 x 371 |
| Preview area, with a line each side | 860 x 495 | 620 x 371 |
| Play controls, inside the preview area | 40 high | 36 high |
| 16:9 picture | 780 x 439 | 574 x 323 |
| Right panel | 280 x 495 | 240 x 371 |
| Line above the timeline | 1 | 1 |
| Timeline, total | 364 high | 288 high |
| - edits row / tools / overview / ruler | 28 / 32 / 36 / 24 | 28 / 32 / 36 / 24 |
| - lanes | 244 high | 168 high |
| Lane names | 96 wide | 76 wide |
| Timeline width for footage | 1344 | 1024 |

- Drag the lines between panels. Limits: left 220 to 480, right 220 to 400, timeline 240 to 70% of the window. Double-click a line to reset it. Sizes are remembered.
- Bigger windows give extra width to the preview and extra height half to the preview, half to the lanes.
- Smallest window 1100 x 700. At that size tool buttons show icons only, with the name and key on hover.
- Type: 12 px for controls and lists, 11 px only for ruler numbers and clip names, 13 px for panel tabs and words. Nothing larger in the editor. Rows 24 to 28 px high.

## 3. Top bar
- **Project name** opens: **New project**, **Open project...**, **Recent**, **Rename**, **Show in folder**, **Settings**, **Keyboard shortcuts**.
- **Undo**, **Redo**. Hover names the step: **Undo: Delete clip**.
- **History** drops down a list, newest first: time, **You** or **Claude**, what happened. Click a step to go back to it. Later steps stay, greyed, until something new is done.
- **Claude slot**: fixed, 440 px wide (300 in the small window), so messages never push anything. Section 8.
- **Saved** or **Saving**. There is no Save button; Ctrl+S just flashes **Saved**.
- **Export** is the only filled button in the window.

The app opens the last project as it was left. The Claude slot and the **Changes** tab belong to the separate Claude part: built without it, the slot is blank and the right panel has only Details. No credits, sign-in or key appears anywhere in this build.

## 4. Left panel
Four tabs.

**Media**
- **Add files** and a search box. Filter: **All**, **Video**, **Images**, **Sound**.
- Rows, 48 px: small picture, name, length, and a state only while there is one: **Getting ready 40%**, **Writing down words 34%**, **No words**, **File missing**. A tick and number show how often it is used in this edit.
- Click selects. Double-click opens it in the preview as a source (section 5). Drag to the timeline or the preview.
- Right-click: **Add at playhead**, **Show in folder**, **Write down the words**, **Find file...**, **Rename**, **Remove from project**. Removing a used file asks: **"kitchen.mp4 is used 3 times. Remove it and those clips?"** **Remove**, **Cancel**.

**Words**
- Two choices on top: **This edit** and **Whole file**. Search box with **3 of 41** and up/down arrows.
- Each line has its time on the left. Only lines in view are drawn, so 2.5 hours scrolls freely.
- Click a word: the playhead goes there. Drag across words, then Delete: that footage is cut. In **Whole file**, the selection button is **Add to edit**.
- Cut lines stay in place, struck through, with **Bring back** on the right. Words cut by Claude carry the Claude mark.
- Double-click a word to fix its spelling. The fix applies wherever that footage is used.
- If the same footage is used twice, each use has its own line in **This edit**.

**Text**
- **Add text**, then samples to click or drag: **Plain**, **Bold**, **Label**, **Big word**.
- **Captions**: on or off, style (**Clean**, **Bold**, **Highlight word**), size, place (**Low**, **Middle**, **High**), words at once (1 to 7).

**Effects** (drag onto a clip, or click to add at the playhead)
- Zoom: **Slow push in**, **Snap zoom**, **Zoom and hold**.
- Moment: **Freeze frame**, **Flash**, **Shake**.
- Resting the mouse on one plays it on the current picture in the preview.

**Background job line**, 24 px at the bottom, only while something runs: **Writing down words, 34%, about 4 min left** and **Pause**. Click for the full list.

## 5. Preview
- Shows exactly what exports. Outside the picture is plain dark gray.
- Controls: time now / total, **Previous join**, **Play**, **Next join**, shape, volume, **Full window**.
- Shape belongs to the edit: **16:9**, **9:16**, **1:1**, **4:5**. If the video doesn't fit the shape it fills the frame; drag it to choose what shows.

**Source view.** Double-clicking a file shows the raw file here. A 28 px bar on top reads **Source: stream.mp4** with **Back to edit** (Esc). The play line shows the whole file, with bars where any edit already uses it. **I** and **O** mark start and end. **Add to edit** (Enter) inserts at the playhead; **Add as overlay**; **New edit from this**. The timeline stays on screen and unchanged.

### Moving and resizing on the preview
Works for images, overlay video and text.

| Do this | Result |
|---|---|
| Click it | Selects it here and on the timeline. Topmost first; click again for the one beneath |
| Drag inside | Moves. Shift keeps it straight |
| Drag a corner | Resizes, keeping its proportions. Alt resizes from the center |
| Drag a side | Images and video: crops. Text: changes line width |
| Drag the dot above it | Turns. Catches at 0, 45 and 90 degrees |
| Arrow keys, after clicking it here | 1 px; Shift 10 px. An outline around the preview shows it has the keys |
| Double-click text or a caption | Type in place. Esc or click away to finish |
| Delete | Removes it |

- It catches on the center, the edges and a 5% margin, within 6 screen px, with a thin line. Ctrl turns that off during the drag.
- A small label shows size or position while dragging: **42%**. Corners are 8 px squares with a 16 px grab area. It may hang over the edge; at least 16 px always stays reachable.
- A selected zoom shows its frame and a draggable center dot: **Aim**.
- One drag is one undo step.

## 6. Right panel: Details
Shows only what fits the selection. Numbers can be dragged, typed, or reset by double-click. Each group is a plain heading and rows.

| Selected | Controls |
|---|---|
| Nothing | Edit name, **Shape**, **Volume** for everything, length |
| Main clip | **Volume**, **Mute**, **Speed** (0.25x to 4x), **Fade in**, **Fade out**, **Size**, **Position**, source name and time, **Show in source** |
| Image or overlay video | **Show for**, **Size**, **Position**, **Turn**, **See-through**, **Comes in** and **Goes out** (**None**, **Fade**, **Pop**, **Slide**, **Shake**), **Moves with the video**; video also has volume |
| Text | Words, font, size, color, outline, background, **Show for**, **Comes in**, **Goes out** |
| Caption | Words, **Hide this caption**, **Back to spoken words** |
| Zoom | **Amount** (1.05x to 4x), **Aim**, **Ease in**, **Hold**, **Ease out** |
| Sound | **Volume**, **Fade in**, **Fade out**, **Turn talking down** (amount), **Moves with the video** |
| Cut mark | Words removed, length, who cut it, reason, **Play cut part**, **Bring back** |
| Several things | Count, and only the controls they share |

## 7. Timeline

### 7.1 Lanes, top to bottom
| Lane | Holds | 1440 | 1100 |
|---|---|---|---|
| **Captions** (only when on) | Words from speech | 22 | 20 |
| **Text** | Titles and labels | 26 | 22 |
| **Overlay** | Images, gifs, extra video | 40 | 30 |
| **Effects** (only when used) | Zooms drawn as ramps, freeze, flash, shake | 18 | 16 |
| **Main** | The video: name, small pictures, its own sound wave | 72 | 56 |
| **Music** | Long sound | 32 | 26 |
| **Sound effects** | Short sounds | 26 | 22 |

- With a 1 px line under each, all seven fill 243 of 244 px in the large window. Main takes the space of lanes that are not showing.
- In the small window all seven need 199 of 168 px, so the lanes scroll up and down. Main always stays in view.
- Two things at the same time on one lane make a second row of that lane (up to 4: **Overlay 2**). Higher rows are in front. An empty extra row goes away.
- Lane names carry **Mute** and **Hide**, shown on hover or when active. Right-click: **Lock**, **Select all on this lane**.
- Empty lanes are just a lane. A hint shows only while dragging: **Drop to place here**.

### 7.2 How things stay together
- Main closes up: delete or shorten a clip and everything after it moves left.
- Captions and effects belong to the footage. They go with it, and come back with it.
- Overlays, text and sound effects stay with the moment of video under their start. Music does not. **Moves with the video** switches this.
- Deleting a main clip also deletes overlays, text and sound effects lying wholly on it, and says so: **Deleted clip and 2 things on it. Undo**. One that reaches past the clip is kept and starts at the join.

### 7.3 Mouse
| Do this | Result |
|---|---|
| Click a clip | Selects it. The playhead stays |
| Click empty lane space | Clears the selection, moves the playhead there |
| Click or drag the ruler | Moves the playhead; the picture follows |
| Shift+drag the ruler | Marks a stretch across all lanes. Delete removes it, Ctrl+C copies it |
| Shift+click / Ctrl+click | Selects everything between / adds or removes one |
| Drag on empty space | Box select |
| Drag a Main clip | Reorders. A line shows where it lands; the others make room |
| Drag a Main clip up to Overlay | Lifts it out of Main; Main closes up |
| Drag anything else | Moves it in time, or to another row of the same kind |
| Alt+drag | Leaves the original and drags a copy |
| Drag an edge | Trims or brings footage back. The preview shows the edge frame; a label shows **-0.8s**. Images stretch to any length |
| Shift+drag an edge | Fine trim: 4 px per frame, at any zoom |
| Drag a top corner of a clip with sound | Fade in or out |
| Drag the line across a sound wave | Volume. Label: **80%** |
| Double-click a clip | Opens Details; on text, starts typing |
| Click a cut mark | Shows **Cut 4.2s: said twice**, **Play cut part**, **Bring back** |
| Right-click | **Split**, **Copy**, **Cut**, **Paste**, **Duplicate**, **Delete**, **Delete and leave gap** (Main) or **Delete and close up** (other lanes), **Speed**, **Freeze frame here**, **Detach sound**, **Show in source** |
| Wheel / Shift+wheel / Ctrl+wheel | Lanes up and down / sideways / zoom at the mouse |
| Middle-button drag | Slides the view |
| Esc during any drag | Cancels it |

- Edges catch on the playhead, clip edges and cut marks within 8 px, with a thin line. **Snap** turns it off; holding Ctrl turns it off for one drag.
- The edge grab area is 8 px inside the clip. Below 24 px wide, a selected clip gets its grab areas outside its edges.
- Dragging to within 40 px of either end scrolls, faster nearer the end.
- A gap in Main is dark with thin diagonal lines, reading **Gap 3.2s**. Click it for **Close gap**. It exports as black.

### 7.4 Keys
| Key | Does |
|---|---|
| Space | Play or pause |
| J / K / L | Back / stop / forward; press again for faster |
| Left / Right; with Shift | One frame; one second |
| Up / Down | Previous / next join |
| Home / End | Start / end |
| Ctrl+B or Ctrl+K | Split the selected clips at the playhead, or the Main clip if none is selected |
| Q / W | Remove the part of this clip left / right of the playhead |
| Delete or Backspace | Delete. Main closes up; other lanes leave space |
| Shift+Delete | The other way round: Main leaves a gap; other lanes close up |
| Ctrl+C / X / V / D | Copy / cut / paste / duplicate right after |
| Ctrl+A | Select everything in this edit |
| Ctrl+Z; Ctrl+Shift+Z or Ctrl+Y | Undo; redo |
| Ctrl+plus / minus; Shift+Z | Zoom at the playhead; fit all |
| N / M | Snap / mute the selection |
| T | Add text at the playhead |
| I / O / Enter | Source view: start, end, add to edit |
| Ctrl+F | Search words |
| Ctrl+I / Ctrl+E | Add files / export |
| Ctrl+Tab | Next edit |
| F | Full window preview |
| Esc | Cancel, close, or clear the selection |
| ? | Keyboard shortcuts |

Letter keys do nothing while typing. Every button shows its key on hover. Tab moves through panels; everything can be reached without a mouse.

### 7.5 Dropping files
Drop anywhere in the window. The target lights with a thin outline and one line of text, and a shape of the real length shows where it will land.

| Dropped on | Result |
|---|---|
| Empty project, anywhere | Added to Media; videos also go on Main in name order |
| Media | Added to the list only |
| Main, at a join | Goes between, the rest moves right. Label: **Insert here** |
| Main, middle of a clip | Same, splitting that clip. Label: **Split and insert** |
| Overlay | Placed at that time. Images last 4 s; gifs play once |
| Music or Sound effects | Placed at that time |
| Wrong kind of lane | Goes to the right kind at the same time. Label: **Goes to Music** |
| Preview | Image or video becomes an overlay where dropped, at the playhead |
| Anywhere else | Added to Media |

An image dropped on Main becomes a 4 s still. New overlays are half the frame's width, never larger than the frame. Several files go one after another. A file it can't read: **Can't read notes.pdf. Use video, images or sound.** The others still go in.

### 7.6 Pasting
- An image from the clipboard is saved inside the project as **Pasted image 1**, placed on Overlay at the playhead for 4 s, centered and selected.
- Files copied in Explorer follow the same lane rules, at the playhead. If Media was clicked last, a paste only adds to the list.
- Copied clips paste at the playhead on their own lane. On Main they insert. Several keep their spacing. This works between edits, and any footage can be used any number of times.
- Plain text does nothing on the timeline: **Press T to add text.**

### 7.7 Two and a half hours
- **Fit** shows 2:31 as about 7 seconds per pixel (9 in the small window). Closest zoom is 24 px per frame. The slider is even in feel, not in seconds.
- **Ruler** labels are at least 80 px apart, from: 1, 5, 10 frames; 1, 2, 5, 10, 15, 30 s; 1, 2, 5, 10, 15, 30 min. At Fit that is every 10 min, or 15 in the small window.
- **Overview strip**: always the whole edit, never zoomed. It shows loudness, joins, Claude's changes, the playhead, and a box around the part in view. Drag the box to move, drag its ends to zoom, click outside it to jump, double-click for Fit. The box is never under 12 px wide. It is also the sideways scrollbar.
- Clips under 3 px wide are drawn together as one block with the count on hover: **14 clips**. Clicking the block zooms in until they separate. Names show from 48 px, small pictures from 32 px.
- Cut marks closer than 12 px join into one with a number: **9**. Click lists them, each with **Play cut part** and **Bring back**.
- Zoom keeps the point under the mouse still. While playing, the view turns a page at the right edge. If the person scrolls away it stays put until they press Play again or move the playhead.
- Scrubbing fast shows the nearest ready picture, then the exact one on stopping. No spinner over the preview.

### 7.8 Several finished videos from one long one
- Each edit is a tab in the edits row: name and length. **+** offers **Empty edit**, **Copy of this edit**, **New edit from selection**.
- The long video stays in its own edit, so clips never eat into it. Mark a stretch or select clips there, right-click, **New edit from selection**; the original is unchanged.
- Click switches, and each tab remembers its zoom and playhead. Drag to reorder. Double-click renames. Right-click: **Rename**, **Duplicate**, **Export**, **Delete**.
- Tabs are 96 to 180 px wide. When they don't fit, the row scrolls and **All edits (12)** lists them with first picture, length and **Play**.
- **Show in source** on a clip, and the bars in source view, tell where each edit came from.

## 8. Claude
There is no chat box. The person talks to Claude in Claude. The app shows state and results.

### 8.1 The slot in the top bar
| State | Words | Buttons |
|---|---|---|
| Not connected | **Claude: not connected** | **Connect** |
| Connected, idle | **Claude: connected** | click: **Pause Claude**, **How to connect** |
| A script is running | **Claude is working: searching words** | **Stop** |
| It changed something | **Claude made 23 changes. 8:04 is now 2:10** | **Review**, **Undo all** |
| It made new edits | **Claude made 5 new edits** | **Review**, **Undo all** |
| It failed | **Claude's last step didn't work. Nothing changed.** | **Close** |
| Stopped or paused | **Claude is paused** | **Let Claude continue** |

- "Working" shows only while a script runs. The result shows the moment one finishes, and the count adds up until the person presses **Keep all**. No guessing when Claude is "done".
- **Stop** ends the running script with nothing changed and pauses Claude. Claude can still read while paused, not change or export.
- **Connect** opens: **1. Copy this address** (**Copy**). **2. Add it to Claude as a connector.** **3. Ask Claude: "What's in my project?"** A tick appears when Claude first calls.

### 8.2 While Claude works
Nothing locks and playback continues. A change appears all at once, as one undo step. If the person is mid-drag it waits until they let go. The playhead stays on the same footage; if that was cut, it moves to the join. Open tab, zoom and selection stay. New edits appear as tabs but are not opened.

### 8.3 Seeing what changed
The Claude mark is one reserved color plus a shape, so it never relies on color alone:
- **Changed or added clip**: a 3 px bar along its top with a small notch at the left.
- **Cut**: the mark at the join becomes a filled wedge with the length, **-4.2s**.
- **Overview strip**: a tick for every change, so the whole edit reads at a glance.
- **Edits row**: a wedge and a count on every tab Claude touched.
- **Words**: cut lines struck through with a wedge.

Marks stay until **Keep all**. Changing a marked thing by hand clears its mark.

### 8.4 Reviewing
**Review** opens the **Changes** tab; nothing covers the preview or timeline.

```
Details | Changes 23
Claude, 14:02     8:04 -> 2:10
[Play changes]  [Show before]
This edit 18 | Other edits 5
--------------------------------
Listen to this one                  (joins that may sound rough, first)
 1:12  Cut 4.2s  said twice
       "so what I did was..."
       Play          Bring back
All changes
 0:08  Zoom 1.4x on face
       Play          Undo this
 0:31  Added boom.wav
       Play          Undo this
--------------------------------
Undo all                Keep all
```

- **Play** on a row plays from 2 s before to 2 s after. For a cut, that is the new join; **Play cut part** in Details plays what was removed.
- **Bring back** is one click, on the row, on the cut mark and in Words. It returns just that piece, as its own undo step, even after later edits. The row stays and reads **Brought back**, with **Cut again**.
- A brought-back piece goes after the clip holding the footage before it; failing that, before the clip holding the footage after it; failing that, where it was cut. If footage is used twice, it returns to the use it was cut from.
- **Undo this** does the same for anything else. Rows that need another change say **Also removes the zoom on it**.
- **Play changes** steps through them all. Up and Down move between rows, Enter plays, Backspace brings back.
- **Show before** is a switch: preview and timeline show the edit as it was, read only, labelled **Before Claude**. Switch back to carry on.
- New edits are one row each: name, length, where it came from, Claude's reason, **Open**, **Remove**.
- **Undo all** goes back to before Claude's first change since the last **Keep all**, in every edit, including new ones. With no changes by hand since, it happens at once and can be redone. Otherwise: **"This also takes back 3 changes you made."** **Undo all**, **Cancel**.
- **Keep all** clears marks and changes nothing. History still has every step.

What the person set or brought back by hand, Claude leaves alone unless told in chat. Right-click: **Let Claude change this**.

## 9. States
**Empty.** The normal editor, not a welcome screen. Panels and lanes are in place. The preview reads **Drop a video here** with **Add files** beneath; Media reads **No files yet**. Export, Split and Delete are dimmed. Everything else works.

**Getting a video ready.** The clip is on Main at its real length at once, and playing and cutting work within 5 seconds. Small pictures and waves fill in from the part in view outwards; until then the clip is a flat shade with a thin middle line. Words shows **Writing down words, 34%. You can edit while this runs.** and the lines done so far. Work not finished resumes after a restart. Failure: **Couldn't write down the words.** **Try again**. Without speech: **No speech found.**

**Editing.** Sections 4 to 7. Short notes such as **Deleted clip and 2 things on it. Undo** sit in the middle of the tools row for 6 seconds and cover nothing. Blocked actions say why: **Too close to the edge to split.**

**Claude working.** Section 8.2. **Reviewing.** Section 8.4.

**Exporting.** **Export** opens a 480 px window: which (**This edit** or **All edits**, with ticks), **Name**, **Folder**, **Size** (**Same as video**, **1080p**, **720p**), expected file size. Button: **Export** or **Export 5 videos**. Then it closes and the Export button itself shows **Export 42%**; click for each one's progress, time left and **Cancel**. Editing continues, and the export uses the version from when it began. Done: **Kitchen fire is ready.** **Play**, **Show in folder**. Failures name the cause: **Disk is full. Free 1.2 GB and try again.** Names are never overwritten. Closing the app asks: **An export is running.** **Keep exporting**, **Close anyway**.

**Missing file.** The project still opens. The clips keep their place, hatched, with **Missing: kitchen.mp4**; the preview shows the same words. Media shows **File missing** with **Find file...**. Finding one also finds others in that folder. A file of another length warns: **This file is 4 min shorter. Use it anyway?** Export says **1 file is missing** with **Find file...** and **Export without it** (those parts are black).

**After a crash.** The project opens as it was. Note: **Reopened after a problem. Nothing was lost.** If something was: **Your last change was lost.**

## 10. What the looks must keep
Four designs may differ in shade, type and icon style. They must not differ in this:
- Neutral grays with no blue tint. Four levels at most: window, panel, lane, control.
- One color each, muted, for: video, images and overlays, text and captions, sound, effects. One bright color only for Claude's marks, used nowhere else. One only for the playhead. Red only for missing files and errors. Selection is a 2 px near-white outline, not a color.
- None of these may be purple or a glowing blue. The set must stay distinct to people with red-green color blindness.
- Text contrast at least 4.5 to 1, including dimmed labels and names over small pictures (which sit on a solid strip).
- Corners 0 to 3 px. No shadows except on menus and windows that float. No motion except 120 ms fades; none if Windows has animations off.
- Our own simple line icons. Split, Delete, Snap and Export always have words at 1440.

## 11. Choices to check
1. **Delete on Main closes the gap**; Shift+Delete leaves one. The founder asked for both kinds. The earlier "no holes" rule is dropped to allow it.
2. **"Edit"** is our word for a finished clip with its own timeline, because "clip" already means a piece on the timeline.
3. **Claude's changes pile up until "Keep all"**, instead of the earlier 20-second guess.
4. **No starter sounds are planned in the interface.** The person brings their own sound effects. Sounds we ship need a license we own.
5. **"Show before" comes first off the list** if time is short. Marks, Play, Bring back and Undo all do not.
