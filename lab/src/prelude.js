// Turns the one Rust function into the commands a script can use. Gives back the function that writes the answer.
((call) => {
  const run = (name, ...args) => {
    const r = JSON.parse(call(name, JSON.stringify(args)));
    if ("error" in r) throw new Error(r.error);
    return r.ok;
  };
  const isObject = (x) => x !== null && typeof x === "object" && !Array.isArray(x);
  const span = (name) => (a, b) => (isObject(a) ? run(name, a.start, a.end) : run(name, a, b));
  const nameOf = (x) => (isObject(x) ? x.name : x);
  const text = (v) => (typeof v === "string" ? v : JSON.stringify(v) ?? "");
  // Plain lines cost fewer tokens than JSON with escaped line ends.
  const show = (v) => {
    if (Array.isArray(v)) return v.length ? v.map(text).join("\n") : "(empty list)";
    if (isObject(v)) return Object.entries(v).map(([k, x]) => `${k}: ${Array.isArray(x) && x.length ? "\n" + x.map(text).join("\n") : text(x)}`).join("\n");
    return text(v);
  };
  const log = (...a) => void run("log", a.map(show).join(" "));
  Object.assign(globalThis, {
    open_video: (path) => run("open_video", isObject(path) ? path.path : path),
    status: (o) => run("status", o),
    read_words: span("read_words"),
    word_times: span("word_times"),
    search_words: (words, o) => run("search_words", words, o),
    loud_moments: (o) => run("loud_moments", o),
    make_clip: (a, b) => run("make_clip", typeof a === "string" ? { name: a, ...b } : a),
    change_clip: (a, b) => run("change_clip", nameOf(a), b ?? a),
    check_clip: (a) => run("check_clip", nameOf(a)),
    delete_clip: (a) => run("delete_clip", nameOf(a)),
    look: (...t) => run("look", t.flat()),
    sec: (t) => (typeof t === "number" ? t : String(t).split(":").reduce((s, p) => s * 60 + Number(p), 0)),
    clock: (s) => [s / 3600, (s / 60) % 60, s % 60].map((n, i) => String(Math.floor(n)).padStart(i ? 2 : 1, "0")).join(":"),
    log,
    console: { log, error: log, warn: log, info: log },
  });
  return show;
})
