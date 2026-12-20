# Development rules

These rules cover how the team builds and tests. Product rules are in [PRODUCT_DECISIONS.md](PRODUCT_DECISIONS.md).

- Tests and tools never play sound out loud. Mute first and check audio by measuring the file.
- Tests run without a window where possible. A window that must open is titled "TEST, not the app", kept small, closed when done, and opened on a secondary display without taking focus.
- Nobody takes over the mouse or keyboard without the project owner's approval.
- Agent programs are capped to 8 of 20 threads. Priority and affinity stay unchanged.
- One heavy job runs at a time, builds use at most 4 jobs, and the session and workers stay under 8 GB of memory.
- Test exports use clips under 30 seconds. Speed goals are measured once, and the report says they were taken under the cap.
- The standing team has ten roles: lead, core, player, timeline, left panels, right panels, bridge, integrator, tester by hand, tester with Claude. A role is added only when none can do the job and removed when no longer needed.
- Each role keeps notes in `company/team/<name>.md` (what it built, where, what went wrong, what to watch for; under 400 words). It reads them first and updates them last.
- The bridge's `helper` code is taken over as it is, with no second version. One engineer owns Claude's tools and the connection.
- `company/FIELD_NOTES.md` (what went wrong in a full highlight run) and `company/TOOLS_TEST.md` (measured results of the two-tool approach) are requirements and evidence.
- Measurements use the reference machine: RTX 3060, 20 threads.
