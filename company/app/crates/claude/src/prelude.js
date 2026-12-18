// Turns the one Rust function into the commands a script can use. Gives back the function that writes the answer.
((call) => {
  // NaN and Infinity turn into null on the way over, and null means "not given". Better to say so.
  const real = (name, v, path) => {
    if (typeof v === "number" && !Number.isFinite(v)) throw new Error(`${name}: ${path} is ${v}, not a real number.`);
    if (v !== null && typeof v === "object") for (const k of Object.keys(v)) real(name, v[k], `${path}.${k}`);
  };
  const run = (name, ...args) => {
    args.forEach((a, n) => real(name, a, `argument ${n + 1}`));
    const r = JSON.parse(call(name, JSON.stringify(args)));
    if ("error" in r) throw new Error(r.error);
    return r.ok;
  };
  const isObject = (x) => x !== null && typeof x === "object" && !Array.isArray(x);
  const text = (v) => (typeof v === "string" ? v : JSON.stringify(v) ?? "");
  // Plain lines cost fewer tokens than JSON with escaped line ends.
  const show = (v) => {
    if (Array.isArray(v)) return v.length ? v.map(text).join("\n") : "(empty list)";
    if (isObject(v)) return Object.entries(v).map(([k, x]) => `${k}: ${Array.isArray(x) && x.length ? "\n" + x.map(text).join("\n") : text(x)}`).join("\n");
    return text(v);
  };
  const log = (...a) => void run("log", a.map(show).join(" "));
  const methods = ["add", "cut", "bring_back", "remove", "move", "trim", "split", "freeze", "speed", "volume", "sound_early", "fade", "reframe", "shorten_pauses",
    "zoom", "flash", "shake", "black", "grey", "cover", "text", "sound", "music", "place", "captions", "settings", "hide_words",
    "check", "export", "clips", "items", "rename",
    "hide_jumps", "story", "crop", "character", "prop", "animate", "push", "animations",
    "stretch", "done", "slices", "keep", "drop", "good", "open_again", "order", "show", "look"];
  const timeline = (name, opts) => {
    const made = run("timeline", name, opts ?? {});
    const t = { id: made.id, name: made.name, toString: () => made.id };
    for (const m of methods) t[m] = (...a) => run("t." + m, made.id, ...a);
    // "" + t.add(...) is one line, not [object Object]; JSON.stringify leaves it out.
    const add = t.add;
    t.add = (...a) => {
      const r = add(...a);
      if (isObject(r) && Array.isArray(r.clips)) {
        const warn = r.warn ? `, ${r.warn.length} warning${r.warn.length === 1 ? "" : "s"}` : "";
        Object.defineProperty(r, "toString", { value: () => `${r.clips.join(",")} at ${r.at}, ${r.length}${warn}` });
      }
      return r;
    };
    return t;
  };
  const id = (x) => (isObject(x) ? x.id : x);
  // No clock and no random numbers: a script may be run again if the person changes something meanwhile.
  const noClock = () => { throw new Error("There is no clock or random number in a script. Use the times of the video."); };
  Math.random = noClock;
  globalThis.Date = function () { noClock(); };
  try { Object.defineProperty(globalThis.performance, "now", { value: noClock }); } catch (e) { delete globalThis.performance; }
  Object.assign(globalThis, {
    project: () => run("project"),
    guide: (topic) => run("guide", topic),
    outline: (m, o) => run("outline", id(m), o ?? {}),
    words: (m, a, b, o) => run("words", id(m), a, b, o ?? {}),
    loud: (m, a, b, o) => run("loud", id(m), a, b, o ?? {}),
    skim: (m, a, b) => run("skim", id(m), a, b),
    character: (o) => run("character", o),
    characters: () => run("characters"),
    remove_character: (f, o) => run("remove_character", String(id(f)), o ?? {}),
    find: (m, p, o) => run("find", id(m), p, o ?? {}),
    sounds: (q) => run("sounds", q ?? ""),
    history: () => run("history"),
    jobs: () => run("jobs"),
    stop: (j) => run("stop", String(id(j))),
    remove_edit: (t) => run("remove_edit", Array.isArray(t) ? t.map((x) => String(id(x))) : String(id(t))),
    wait_for: (j) => run("wait_for", j),
    // Pictures of a file at its times, or of an edit as it will be exported: the same as t.look(times).
    look: (what, times, o) => (/^t\d+$/.test(String(id(what))) ? run("t.look", id(what), times === undefined ? {} : times, o ?? {}) : run("look", id(what), times, o ?? {})),
    person_asked: (yes) => run("person_asked", yes !== false),
    fix_words: (m, heard, text) => run("fix_words", id(m), heard, text),
    restore: (t) => run("restore", id(t)),
    undo: () => run("undo"),
    title: (s) => run("set_title", s),
    timeline,
    sec: (t) => (typeof t === "number" ? t : String(t).split(":").reduce((s, p) => s * 60 + Number(p), 0)),
    clock: (s) => [s / 3600, (s / 60) % 60, s % 60].map((n, i) => String(Math.floor(n)).padStart(i ? 2 : 1, "0")).join(":"),
    log,
    console: { log, error: log, warn: log, info: log },
  });
  return show;
})
