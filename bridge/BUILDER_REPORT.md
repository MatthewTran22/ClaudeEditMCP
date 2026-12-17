The bridge and helper are built in `C:\Users\yourl\AppData\Local\Claude-Data\claude_pzs8sxrjxfjjc\scratch-workspaces\c9d06522-ee37-428e-950b-48ccf41a50a4\93daa264-be7d-4bed-b187-18da1fd10ee4\scratch-2026-12-17-ee93ef\bridge`, with README.md and PROTOCOL.md.

**Works**
- All 29 automated tests pass. They cover 20 people at once each reaching only their own computer, every state sentence, replaced secrets, size limits, nothing private on disk, and one charge after a helper or bridge crash.
- Real run (MCP client, bridge, helper, own lab copy):
  - Clip made, 1 credit charged; changing it was free.
  - Failed export: credit returned.
  - Helper killed mid-call: Claude told at once; one charge after restart.
  - Slow work became a job number, fetched later.
  - No credits: one sentence; worked after `add-credits`.
  - Helper off, lab off: plain sentences.
  - Ledger adds up.
- My programs are stopped and test clips deleted.

**Does not, or not tried**
- Claude itself never called it, only a test client. Claude on the web can't: no https, and it listens on this computer only.
- Real computer sleep is untested, only a silent connection.
- The helper runs a clip-making script twice: first to count new videos, then for real. The real app won't need this.
- Someone who alters the app can avoid paying, because videos are made on their computer.
- Anyone can create new people, each with 3 free credits. Fix before going online.

**Not decided**
- Changing a paid clip is always free, even into a completely different one. Keep that?
- Two computers connected: the bridge refuses until one closes. Or let the person choose?
- A video reported after its 60-minute hold ran out is still charged if a credit is left. OK?
- How long to keep the call log.
- The real credits page, price and sign-in.
