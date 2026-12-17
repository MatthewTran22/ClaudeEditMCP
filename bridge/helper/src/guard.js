const __end = (() => {
  // Runs before and after Claude's script, to notice which new videos it makes.
  const { status, open_video, make_clip, change_clip, delete_clip } = globalThis;
  const known = KNOWN, allowed = ALLOWED;
  const done = new Set(), touched = new Set();
  const name = (x) => String(x !== null && typeof x === "object" ? x.name : x).trim();
  // Clips that are finished, or paid for and being changed. Changing those is free.
  const start = () => {
    const s = status();
    const paid = known[s.folder] || [];
    for (const c of s.clips || []) if (c.file !== "being made" || paid.includes(c.name)) done.add(c.name);
  };
  // The lab shows the line where an error came from. That must be Claude's line, not one of ours.
  const run = (command, args) => {
    try { return command(...args); } catch (e) {
      e.stack = String(e.stack).split("\n").filter((l) => !(Number(/script:(\d+)/.exec(l)?.[1]) <= LINES)).join("\n");
      throw e;
    }
  };
  globalThis.open_video = (...a) => { const r = run(open_video, a); done.clear(); touched.clear(); start(); return r; };
  globalThis.make_clip = (...a) => { const r = run(make_clip, a); touched.add(r.name); return r; };
  globalThis.change_clip = (...a) => { const r = run(change_clip, a); touched.add(r.name); if (done.has(name(a[0]))) done.add(r.name); return r; };
  globalThis.delete_clip = (...a) => { const r = run(delete_clip, a); done.delete(name(a[0])); touched.delete(name(a[0])); return r; };
  start();
  return () => {
    if (!touched.size) return;
    const s = status();
    const names = s.clips.filter((c) => touched.has(c.name) && !done.has(c.name) && c.file === "being made").map((c) => c.name);
    if (names.length > MOST) throw new Error("One script can make at most MOST new videos. Make the rest in the next one.");
    // An error undoes the whole script, so without a permit nothing is made.
    if (names.some((n) => !allowed.includes(n))) throw new Error("@@NEW" + JSON.stringify({ folder: s.folder, names }) + "@@");
  };
})();
