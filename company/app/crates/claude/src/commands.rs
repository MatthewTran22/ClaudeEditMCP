//! Every command a script can use, once, with its arguments and one example. `search` answers from this
//! list, and a test asks the sandbox itself for its commands and checks that each one is here.

/// Where a command lives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Where {
    /// `project()`, `words(...)`: a global of the script.
    Global,
    /// `t.zoom(...)`: a command of an open edit, `t = timeline("t1")`.
    Edit,
}

pub struct Command {
    pub name: &'static str,
    pub at: Where,
    pub args: &'static str,
    pub what: &'static str,
    pub example: &'static str,
    /// Other words a person (or Claude) would look it up by.
    pub keys: &'static str,
}

impl Command {
    /// `t.zoom` or `words`.
    pub fn full_name(&self) -> String {
        match self.at {
            Where::Global => self.name.to_string(),
            Where::Edit => format!("t.{}", self.name),
        }
    }

    pub fn text(&self) -> String {
        format!(
            "{}({}): {} Example: {}",
            self.full_name(),
            self.args,
            self.what,
            self.example
        )
    }
}

#[rustfmt::skip]
const fn g(
    name: &'static str,
    args: &'static str,
    what: &'static str,
    example: &'static str,
    keys: &'static str,
) -> Command {
    Command { name, at: Where::Global, args, what, example, keys }
}

#[rustfmt::skip]
const fn e(
    name: &'static str,
    args: &'static str,
    what: &'static str,
    example: &'static str,
    keys: &'static str,
) -> Command {
    Command { name, at: Where::Edit, args, what, example, keys }
}

#[rustfmt::skip]
pub const COMMANDS: &[Command] = &[
    g("project", "", "files, edits, window, what the person watches, the next step.", "return project()", "open edits list files"),
    g("guide", "\"story\"|\"edit\"|\"creative\"", "the know-how of turning a recording into a video with a story, of editing one, and of split screens, characters and chat.", "return guide(\"edit\")", ""),
    g("outline", "m, {step:120} or {story:true}", "one line per stretch of a long file: words, laughter, how it starts. {story:true}: one line per 10 minutes of the whole recording (asks for all its words and says the wait): topics, what they say they will do, how it went, laughs, quiet.", "return outline(\"m1\", {story:true})", "overview stream story understand whole plan"),
    g("character", "{name, like, colour, outline, eyes, face, parts, picture}", "makes a character of the project, once, to use by name all through the video; the same name changes it. like: blob, bot, bean or block; parts add shapes in its own square, -1 to 1, y down: [\"ellipse\"|\"rect\", x, y, w, h, \"#colour\", \"tag\"], [\"line\", x1, y1, x2, y2, \"#colour\", \"tag\"], [\"poly\", [[x,y],...], \"#colour\", \"tag\"]; tags body, head, arm_left, arm_right, leg_left, leg_right, other. eyes: dots, round, square, visor. picture:\"m5\": a picture the person brought. Gives {id:\"f1\"}.", "const nervy = character({name:\"Nervy\", like:\"blob\", colour:\"#f28c28\", parts:[[\"line\",0,-1,0,-1.4,\"#222222\",\"head\"]]})", "make draw create little figure janky mascot blob bot bean block original own"),
    g("characters", "", "lists the project's characters (with their ids and uses) and the four to start from.", "return characters()", "list figures mascots"),
    g("remove_character", "\"f1\", {with_uses}", "removes a character; refused while it is used, unless with_uses:true takes the uses too. Undo brings it back.", "remove_character(\"f1\")", "delete figure"),
    g("loud", "m, from, to, {most:8}", "the loudest moments of a stretch (at most 3 hours), to a tenth of a second, each with its level and how far over the usual level of the stretch, and the words around it. A yell, a hit or a push lands on this time; with no loudness, on the words.", "return loud(\"m1\", \"7:00\", \"7:45\")", "peak yell shout volume loudest scream audio level"),
    g("skim", "m, from, to", "one sentence a minute, the one most reacted to, as plain text; at most 3 hours. For parts the story outline does not make clear.", "return skim(\"m1\", \"1:00:00\", \"2:00:00\")", "story read quickly summary overview"),
    g("words", "m, from, to, {each_word}", "the speech as plain text, lines \"[1:02:03] text\", at most 40 minutes. Read it only around the moments you will cut. {each_word:true} (at most 2 minutes): every word with its time to a tenth of a second and its level.", "return words(\"m1\", \"1:02:00\", \"1:10:00\")", "read transcript speech"),
    g("find", "m, \"phrase\", {near}", "where a phrase is said in a file.", "return find(\"m1\", \"pull up\", {near:\"1:12:40\"})", "search phrase said"),
    g("sounds", "\"what for\"", "the app's own sound effects, searchable by what they are for.", "return sounds(\"stop awkward\")", "library effects"),
    g("history", "", "the last steps, the person's and yours; undone ones are marked.", "return history()", "steps undo"),
    g("jobs", "", "videos being made or finished, with their ids, percent and time left.", "return jobs()", "export progress"),
    g("stop", "\"j7\"", "stops a video you started that is still being made. It then says Cancelled.", "stop(\"j7\")", "cancel export abort job"),
    g("remove_edit", "\"t2\" or [\"t2\",\"t3\"]", "moves an edit to the bin, for leftovers. Nothing is deleted for good: restore(\"t2\") brings it back.", "remove_edit(\"t2\")", "delete edit bin leftover clutter"),
    g("wait_for", "\"j7\"", "waits for a video that an earlier script started.", "return wait_for(\"j7\")", "export job finish"),
    g("look", "m or t, times, {grid:true}", "pictures of a file at times (look(\"m2\", [\"9:16\"])), or of an edit as exported, zooms in (look(t, [\"0:30\"])). Same as t.look(times). {grid:true} draws lines at every tenth, labelled 0.1 to 0.9 along the top and left: read a crop box off one picture as [left, top, right, bottom]. t.look also takes words said on the edit instead of a time.", "look(\"m2\", [\"1:02:03\", 4000])", "picture frame still screenshot see check zoom"),
    g("person_asked", "true", "at the top of a script: the person asked in chat, so what they set by hand may change.", "person_asked(true)", "hand allowed"),
    g("fix_words", "m, \"heard\", \"text\"", "corrects a misheard name everywhere in a file's words.", "fix_words(\"m1\", \"Vidal\", \"Vedal\")", "spelling name"),
    g("restore", "\"c13\"|\"t2\"", "brings back a removed clip, or an edit from the bin.", "restore(\"t2\")", "bin undelete"),
    g("undo", "", "takes back your own last step; a script of its own.", "undo()", "back"),
    g("title", "\"text\"", "names this script's step in History.", "title(\"Tighten the intro\")", "name step"),
    g("timeline", "nothing, or {shape, captions}", "gives the project's one edit; there is only one, never a second (change it; undo goes back). A name is only for the very first call of a new project, which names the edit. The answer is t, which has the edit's commands.", "const t = timeline()", "edit open edits new create make"),
    g("sec", "\"1:02:03\"", "a time as seconds.", "sec(\"1:02:03\")", "seconds convert"),
    g("clock", "seconds", "seconds as \"1:02:03\".", "clock(3723)", "time format"),
    g("log", "anything", "adds a line to the answer without returning.", "log(\"checking\", t.clips())", "print console"),
    e("add", "m, {from, to, near, leave_out, pauses, after, before, first, order, exact, slice}", "puts one moment of a file in the edit, by first and last words or times. A time as from moves back to the start of its sentence, as to forward to its end ({exact:true} keeps it). Words said twice: the one nearest the clip you work on. order:\"recording\" puts it where its time belongs among the clips of the file; {before:\"c3\"}, {after:\"c3\"}, {first:true}.", "t.add(\"m1\", {from:\"pull up\", to:\"we are fine\", pauses:\"gentle\"})", "moment clip put cut together story"),
    e("cut", "\"words\", {why}", "cuts words out of the edit.", "t.cut(\"um so\", {why:\"filler\"})", "words remove"),
    e("bring_back", "c", "brings back a clip that was cut away.", "t.bring_back(\"c4\")", "restore"),
    e("remove", "c or \"t2\"", "switches a clip off, or puts an edit in the bin. Nothing is deleted for good.", "t.remove(\"c3\")", "delete bin"),
    e("move", "c, {after}|{first:true}", "moves a clip.", "t.move(\"c3\", {after:\"c1\"})", "order"),
    e("crop", "clips|undefined, [l,t,r,b], {from, until}", "uses only that part of the video, as parts of the frame (0 to 1); it fills the picture, so a face cam can be made big. No box takes the crop away; no clips: all that play. {from, until} (seconds on the edit, or words said) crops only that stretch of one clip: it is split at both points first.", "t.crop(undefined, [0, 0, 0.27, 0.36], {from: \"5:00\", until: \"5:10\"})", "face cam zoom part cut out"),
    e("split", "{at, until, layout, left, right, top, bottom, main, small, gap, background, enter, leave} | \"i40\", {changes}", "puts the video in cells for a while: layout left_right, top_bottom, pip (main, small, corner), thirds, face_big (top:{crop} is the face cam, the game below), free (cells:[{box}]). A cell is {} (the video), {crop:[l,t,r,b]}, {media:\"m4\"} or {colour:\"#1d1b2e\"}. enter and leave: slide, fade, grow, cut. Gives {id, cells:[\"i40.0\",\"i40.1\"]}. t.split(\"i40\", {right:{colour:\"#000000\"}}) changes one; t.remove(\"i40\") takes it away, and what stands in it with it ({keep_inside:true} keeps those on the full frame).", "t.split({at:\"deleting everything\", until:\"it's all gone\", layout:\"left_right\", left:{crop:[0,0,0.27,0.36]}, right:{colour:\"#1d1b2e\"}, enter:\"slide\", leave:\"slide\"})", "split screen cells layout left right pip picture in picture thirds face cam side by side"),
    e("character", "{who, at, until|for, x, y, size, face, faces, moves, strength, walk, path, says, flip, enter, leave, in}", "puts a character on the picture for a while. who: a name or id from characters(), \"blob\" (a starting one) or \"m5\" (a file the person brought). face: calm, happy, laugh, scared, angry, sad, shocked, dead; faces:[[\"words\", \"dead\"]] from then on. moves: shake, bob, waddle, bounce, spin, sweat, tears, steam. walk:{from:[x,y], to:[x,y]} (-0.2 and 1.2 are outside). says:\"words\". in:\"i40.1\" puts it in a cell. size is the character's width as a part of the cell's width inside a cell (1 fills it across; 0.8 is a big one), of the frame's width outside; x and y are counted the same way.", "t.character({who:\"Nervy\", at:\"deleting everything\", until:\"it's all gone\", in:\"i40.1\", face:\"scared\", moves:[\"shake\",\"sweat\"], faces:[[\"it's all gone\", \"dead\"]], says:\"not the database...\"})", "character figure react shake sweat waddle walk face speech bubble stressed scared mascot"),
    e("prop", "{kind, at, until|for, x, y, size, on, moves, in}", "a small drawing: sweat, tear, exclaim, question, anger, heart, star, skull, fire, zzz. on:\"i12\" puts it beside a character, picture or prop, in the same cell.", "t.prop({kind:\"exclaim\", at:\"no way\", for:1, on:\"i12\"})", "sweat drop exclamation question mark emoji"),
    e("animate", "\"i12\", {moves, face, faces, says, x, y, size, walk, flip, replace}", "moves and a face for a character, prop or picture already placed, also one the person brought in (googly eyes, shake, sweat). moves:[\"flinch\"] with at:[times] and away:\"left\" knocks it at each time. says:\"new words\" changes the bubble, says:false takes it away. With property in it, it is an animation over time: see the next entry.", "t.animate(\"i12\", {moves:[\"shake\",\"sweat\"], face:\"scared\"})", "shake picture logo move face change character flinch"),
    e("animate", "\"i40\", {property, keys, over, from, brace, ease} | {property, keys:false}", "a value that changes over time. property: divide (a split of two cells, 0 to 1), cell0.x y width height round crop_left (cell0 is the first cell, as in i40.0), x y size turn opacity (a thing), crop_left top right bottom (a clip or picture). keys:[[when, value, ease]]: when is words said on the edit, seconds, or {clip, at}; ease hold linear soft push overshoot resist. over:0.45 makes each key a push: it starts at the moment with the old value (from, 0.5 for a divide) and arrives over seconds later. brace:\"i41\" lets that thing strain at each push. The same property again replaces it; keys:false takes it away. Gives the times used.", "t.animate(\"i40\", {property:\"divide\", keys:[[\"cars\",0.6],[\"Transformers\",0.7]], over:0.45, ease:\"resist\", brace:\"i41\"})", "animation keyframes divide push move over time opacity slide cell"),
    e("push", "\"i40\", {beats:[[when, value]], ease, over, from, brace, angle}", "pushes the dividing line of a split of two cells on each beat: when is words (or a time) where the push starts, value where the line goes (0 to 1). Finds each moment from the word times; when words are said more than once inside the split, the one after the beat before, where the sound is loudest. ease resist, over 0.5 s. brace is the thing pushed (angle 0 pushes right, 180 left). Gives the times it used.", "t.push(\"i40\", {beats:[[\"the cars\",0.6],[\"the Transformers\",0.7],[\"the Robocops\",0.8],[\"I haven't seen shit\",1.0]], ease:\"resist\", over:0.45, brace:\"i41\"})", "push divide shove beat resist squeeze split line"),
    e("animations", "\"i40\"|nothing", "lists the animations of a thing, or of the whole edit, in plain words: property, keys with time, value and ease, and what is pushed. t.remove(\"a5\") takes one away.", "return t.animations(\"i40\")", "keyframes list animation"),
    e("trim", "c, {start, end}", "moves a clip's edges, in seconds of the footage or by words (looked for in the clip's footage and a minute either side). Refused when under 0.5 s is left.", "t.trim(\"c3\", {end:\"though.\"})", "shorten edge"),
    e("split", "c, at", "splits a clip in two. (A split screen is t.split({...}) with an object: see the next entry.)", "t.split(\"c3\", 1234.5)", "cut"),
    e("freeze", "c, at, {for}", "holds one frame of a clip.", "t.freeze(\"c3\", 1234.5, {for:1.5})", "hold still"),
    e("speed", "c, factor", "0.5 is half speed, 2 is double.", "t.speed(\"c3\", 0.5)", "slow fast"),
    e("volume", "c, percent", "sets a clip's volume.", "t.volume(\"c3\", 80)", "loud quiet"),
    e("sound_early", "c, seconds", "lets a clip's sound lead its picture.", "t.sound_early(\"c3\", 0.2)", "join audio"),
    e("fade", "c, {in, out}", "fades a clip in and out, in seconds.", "t.fade(\"c3\", {in:0.2, out:0.3})", "dissolve"),
    e("reframe", "clips|undefined, {scale, alternate}", "closer framing, to hide a jump between pieces of one shot.", "t.reframe(undefined, {scale:1.25, alternate:true})", "jump cut crop"),
    e("shorten_pauses", "clips|undefined, \"gentle|medium|strong\"", "shortens pauses, never inside a sentence, a breath is left.", "t.shorten_pauses(undefined, \"gentle\")", "silence pause breath"),
    e("zoom", "{at, until, amount, aim, box, arrive, ease}", "zooms to a point (aim:[x,y]) or box with easing.", "t.zoom({at:\"wait\", until:\"we are fine\", amount:1.4, aim:[0.5,0.35], arrive:0.5})", "push snap face punch"),
    e("flash", "{at}", "a short white flash.", "t.flash({at:\"wait\"})", "effect"),
    e("shake", "{at, for}", "a short shake.", "t.shake({at:\"wait\", for:0.4})", "effect"),
    e("black", "{at, for}", "goes to black and back.", "t.black({at:12, for:1})", "fade effect"),
    e("grey", "{at, for}", "black and white.", "t.grey({at:12, for:3})", "gray effect"),
    e("cover", "{at, for, box:[l,t,r,b]}", "hides words already printed on the picture with a blurred box.", "t.cover({at:0, for:60, box:[0,0.72,1,1]})", "hide captions burnt"),
    e("text", "\"words\", {at, for, y, enter, leave, colour, size, in}", "puts a label on the picture; in:\"i40.1\" puts it inside a cell of a split.", "t.text(\"He soared\", {at:\"soared\", for:2.5, enter:\"pop\"})", "label title"),
    e("sound", "\"name\", {at, volume, talk}", "puts a sound effect from the library on a word or time.", "t.sound(\"record_scratch\", {at:\"wait\", volume:80, talk:40})", "effect hit"),
    e("music", "m, {volume, under_talk}", "a music bed for the whole edit.", "t.music(\"m5\", {volume:30, under_talk:40})", "background"),
    e("place", "m, {at, for, x, y, width, enter, crop, in}", "puts a picture, gif or second video on top (any picture the person brought). crop:[l,t,r,b] shows that part. in:\"i40.1\" puts it inside a cell of a split, its x, y and width counted inside the cell.", "t.place(\"m4\", {at:\"words\", for:3, x:0.8, y:0.25, width:0.3})", "overlay image picture"),
    e("captions", "{on, look, words, place}", "our own captions on or off.", "t.captions({on:true, look:\"bold\", words:4})", "subtitles"),
    e("settings", "{volume, fit, shape}", "volume, fit and shape of the edit.", "t.settings({volume:90, fit:\"whole\"})", "shape tall square"),
    e("hide_words", "\"words\"", "removes words from the captions.", "t.hide_words(\"um so\")", "captions"),
    e("hide_jumps", "", "hides jump cuts (two pieces of one shot that meet) with a closer framing on every other clip; the fix for \"N jump cuts\" in check().", "t.hide_jumps()", "jump cut reframe warnings"),
    e("story", "{premise, goal, ending, length, acts, threads} or nothing", "writes the plan of the video, or reads it back. Tell the person in five lines, ask, and stop before cutting.", "t.story({premise:\"He builds a game with AI\", goal:\"a playable game\", ending:\"it runs, barely\", length:\"20:00\", acts:[{name:\"Setup\", from:\"0:00\", to:\"40:00\", change:\"the plan is made\", beats:[[\"2:10\", \"first build fails\", \"turn\"]]}], threads:[\"the crate sound\"]})", "plan acts premise story first"),
    e("check", "{slice, full, pictures, warnings_only}", "length, what will be heard (listed for edits of up to 12 pieces; {full:true} gives it for all, {slice} for one slice), and warnings. {warnings_only:true}: only the length and the warnings.", "return t.check()", "warnings review verify heard"),
    e("export", "{name, size, upscale}", "makes the video after the script is saved, only when the person asked for it. As large as the footage; size:\"1080p\" or \"720p\" is a most, upscale:true goes above the footage.", "t.export({name:\"Best of\"})", "render finish video"),
    e("clips", "", "lists the clips that play.", "return t.clips()", "list"),
    e("items", "", "lists what is on top: text, pictures, sounds, effects (a zoom shows its aim).", "return t.items()", "list effects zoom"),
    e("rename", "\"name\"", "renames the edit.", "t.rename(\"Best of\")", "name"),
    e("stretch", "{minutes}|{to}", "starts the next stretch of raw footage.", "const s = t.stretch({minutes:30})", "raw reel"),
    e("done", "\"s1\"", "ends a stretch: raw moves up, the reel opens in the app.", "t.done(\"s1\")", "raw reel"),
    e("slices", "[{name, why, m, from, to}]", "lists moments as ideas, or lists them with no argument.", "t.slices([{name:\"the fall\", why:\"funny\", m:\"m1\", from:\"1:02:00\", to:\"1:03:00\"}])", "moments ideas"),
    e("keep", "[\"s1\"]", "the person keeps these moments.", "t.keep([\"s1\"])", "slice"),
    e("drop", "[\"s1\"]", "drops moments.", "t.drop([\"s2\"])", "slice"),
    e("good", "\"s3\"", "only when the person said it is good.", "t.good(\"s3\")", "slice approve"),
    e("open_again", "\"s3\"", "reopens a good slice, only when the person asked.", "t.open_again(\"s3\")", "slice"),
    e("order", "[\"s4\",\"s1\"]", "puts the slices in this order.", "t.order([\"s4\", \"s1\"])", "slice"),
    e("show", "\"s3\"", "puts a slice or the whole edit in front of the person in the app; never plays it.", "t.show(\"s3\")", "watch preview slice"),
    e("look", "times | {at} | {slice}", "pictures of the finished edit at times of the edit, zooms and effects drawn (to check a zoom's aim); with no time, the start, middle, effects and end. A missing file is left out and named.", "t.look([\"0:30\", \"1:10\"])", "picture frame still see check zoom"),
];

fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut last = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let now = row[j + 1];
            row[j + 1] = (last + usize::from(x != y))
                .min(row[j] + 1)
                .min(row[j + 1] + 1);
            last = now;
        }
    }
    row[b.len()]
}

/// A sentence for a name that does not exist: the nearest real command, with its arguments and example.
pub fn nearest(name: &str) -> Option<String> {
    let plain: String = name
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    const ALIASES: &[(&str, &str)] = &[
        ("edit", "timeline"),
        ("edits", "timeline"),
        ("open", "timeline"),
        ("openedit", "timeline"),
        ("opentimeline", "timeline"),
        ("gettimeline", "timeline"),
        ("newtimeline", "timeline"),
        ("createtimeline", "timeline"),
        ("newedit", "timeline"),
        ("timelines", "timeline"),
        ("getproject", "project"),
        ("files", "project"),
        ("media", "project"),
        ("transcript", "words"),
        ("search", "find"),
        ("screenshot", "look"),
        ("preview", "look"),
        ("frame", "look"),
        ("print", "log"),
        ("seconds", "sec"),
    ];
    let aliased = ALIASES.iter().find(|(a, _)| *a == plain).map(|(_, c)| *c);
    let found = aliased
        .and_then(|c| {
            COMMANDS
                .iter()
                .find(|x| x.name == c && x.at == Where::Global)
        })
        .or_else(|| {
            // `zoom` alone is a command of an edit.
            COMMANDS.iter().find(|c| c.name == name)
        })
        .or_else(|| {
            let limit = (plain.len() / 3).max(2);
            COMMANDS
                .iter()
                .map(|c| (distance(&plain, &c.name.replace('_', "")), c))
                .filter(|(d, _)| *d <= limit)
                .min_by_key(|(d, c)| (*d, c.at == Where::Edit))
                .map(|(_, c)| c)
        })?;
    let how = if found.at == Where::Edit {
        " (a command of the edit: const t = timeline() first)"
    } else {
        ""
    };
    Some(format!(
        "There is no command {name}. The nearest is {}{how}. {}",
        found.full_name(),
        found.text()
    ))
}
