# Video editor research

## eyes
**Answer:** Claude cannot watch video or hear audio on any surface today. It takes only text and still images. Frames plus a word-timed transcript work well for talking-head editing (cut pauses, retakes, add captions). They work poorly for tone, pacing, music and action.
Image-returning tools do now work in typed claude.ai chats, but that was broken in mid-July to early August 2026 and is still reported broken in voice mode and the API's MCP connector.
A 10-minute video costs roughly 10k-30k tokens if done sensibly (my calculation).

## What Claude accepts (confirmed)
- **All current models:** text and image in, text out ([models](https://platform.claude.com/docs/en/about-claude/models/overview)).
- **Apps:** the upload list has documents and JPEG/PNG/GIF/WebP, with no video or audio. The mobile steps add no other formats ([help page](https://support.claude.com/en/articles/8241126-upload-files-to-claude)). I did not test uploading an MP4.
- **Animated GIFs:** only the first frame is read ([vision docs](https://platform.claude.com/docs/en/build-with-claude/vision)).
- **Connectors:** text and image tool results are supported; audio isn't listed ([connector docs](https://claude.com/docs/connectors/building)).

So the server must do the transcription and frame extraction.

## Limits that matter

| Limit | Value |
|---|---|
| Tool result, claude.ai and Desktop | ~150,000 characters |
| Tool result, Claude Code | 25,000 tokens by default |
| Tool call time, claude.ai and Desktop | 240 seconds |
| Images per claude.ai message | 20 |
| Images per API request | 600 (100 on 200k-context models) |
| Max image | 10 MB, 8000x8000 px |
| Over 20 images in one API request | keep each side under 3,000 px |
| Tools inside the side-panel editor | 45 seconds, 100,000 characters, **text only** |

Sources: [connector docs](https://claude.com/docs/connectors/building), [vision docs](https://platform.claude.com/docs/en/build-with-claude/vision), [app tools](https://claude.com/docs/connectors/building/mcp-apps/app-tools.md).

- **Return frames from the server, not the panel.** If a panel tool returns an image, Claude gets text in its place.
- **Is the 150,000 cap applied to images? Unclear.** With code execution on, larger results are [written to a file](https://claude.com/docs/connectors/building/mcp-apps/troubleshooting#app-doesnt-render-when-tool-results-are-large) instead of shown inline. Yet one developer had a 530 KB (base64) image [read correctly in typed chat](https://github.com/anthropics/claude-ai-mcp/issues/1352) in November. Stay under about 100 KB per image file to be safe.
- **Unknown:** whether the 20-image limit also covers images returned by tools.
- **Rendering:** it can outlast 240 seconds, so start a job and let Claude check on it.

## Image delivery has been fragile
- From about mid-July, Claude [didn't see tool images until the next message](https://github.com/anthropics/claude-ai-mcp/issues/643), and confidently made up what they showed. Users reported it on Desktop, web and iOS. Anthropic says it was fixed in early August.
- Still open: [voice mode](https://github.com/anthropics/claude-ai-mcp/issues/1352) drops tool images, and the [API's MCP connector](https://github.com/anthropics/claude-ai-mcp/issues/969) replaces them with a text note.
- Tool images also [sit inside a collapsed box](https://github.com/anthropics/claude-ai-mcp/issues/238), so users need your panel to see them.

**Cheap safety check:** put a random code in a test frame and confirm Claude reads it back.

## Tokens for 10 minutes (my maths, official image formula)
An image costs (width/28) x (height/28), each rounded up.

| What you send | Tokens |
|---|---|
| Transcript grouped into phrases, ~2,000 words | ~5k-8k (estimate) |
| Same, as JSON for every word | ~40k-60k (guess) |
| 60 frames (one per 10 s) at 640x360 | ~18k |
| Same 60 frames as four 4x4 grids at 1280x720 | ~5k |
| 60 frames at 1280x720 | ~72k |
| 600 frames (one per second) at 640x360 | ~180k |

In a quick test with stock photos, a 4x4 grid at 1280x720 came to 79-118 KB as JPEG. Grids [make small on-screen text harder to read](https://chatcut.io/blog/can-claude-watch-videos). Long chats resend earlier content, so real use will be higher.

## What people report
Most of these come from bloggers or vendors selling editors, usually one run each.

- **The pattern that works:** [video-use](https://github.com/browser-use/video-use) (32.4k stars) always loads a ~12 KB transcript. It makes a filmstrip-plus-waveform picture only where a decision is needed, then rechecks every cut after rendering.
- **Good result:** a marketer turned a 10-minute recording into an [8:41 video plus clips](https://www.supermarketers.ai/claude-code-video-editing) over five days. Whisper's word times drifted over 2 seconds in places, and one cut lost a word.
- **Mostly good:** another creator calls it [about 90% there](https://www.harknessai.nz/articles/claude-code-video-editing-setup). He saw timings up to 0.7 seconds off and still sends long videos to a human.
- **Wrong taste:** in [ChatCut's test](https://chatcut.io/blog/can-claude-edit-videos), Claude cut the best line of a 40.8-second clip, though it flagged the choice. Two passes took 8 min 39 s.
- **Bad arithmetic:** asked for 5 minutes from a 30-minute interview, Claude [claimed 299 seconds but delivered 578](https://tryselects.com/blog/can-claude-edit-videos/). All 11 cuts broke mid-sentence. (Competitor's test.)
- **Errors it can't hear:** Whisper [misheard a name and skipped an "um"](https://aicodewith.ai/en/blog/claude-code-video-editing-vlog-whisper-ffmpeg), and Claude noticed neither.
- **Missed visuals:** eight evenly spaced frames [missed a key on-screen figure](https://chatcut.io/blog/can-claude-watch-videos).

I found no useful Reddit or Hacker News threads, and no independent accuracy study.

## What this means for the build (my judgement)
1. **Start with talking-head video only.** Skip sports, vlogs without speech, and cutting to music.
2. **Let Claude choose words; let the server choose exact cut points.** Claude says "remove words 412-430". The server snaps to silence, adds [30-200 ms padding](https://cdn.jsdelivr.net/gh/browser-use/video-use@main/SKILL.md) and returns the true total length.
3. **Give Claude text for what it can't hear:** pauses, loudness, fillers, repeated takes.
4. **Offer three image tools at most:** an overview grid, a close look at a time range, and a check of finished cuts. Print the time on every frame.
5. **Make every cut easy to undo.** Taste is the weak spot, so "keep that bit" is essential.
6. **Don't advertise "Claude watches your video".** Say it reads the transcript and checks frames.

**Test first:** on web, Desktop and phone, return one grid and confirm Claude reads the code in the same reply.


## panel
**Answer: Yes. Claude can show our editor in a panel beside the chat on web and desktop, where it can play video and update while Claude works. Not every account has the panel yet, and phones don't.**
**On phones the editor can only appear inside the chat or full screen. Rust support exists. ChatGPT runs the same standard.**
**Best fallback: the same editor as a normal web page with a private link. Build that page first and put it inside Claude second, because some users report Claude not showing these panels at all.**

I read docs and user reports. I did not run anything in Claude.

## Confirmed: where it works

| Where | What the customer gets |
|---|---|
| Claude web and desktop | Inside the chat, full screen, or a [side panel](https://claude.com/docs/connectors/building/mcp-apps/display-modes.md) that opens at about half the chat area |
| Claude on iPhone/Android | Interactive views work, but the side panel is [not on mobile yet](https://support.claude.com/en/articles/13454812-use-interactive-connectors-in-claude.md) |
| ChatGPT | [Same standard](https://developers.openai.com/apps-sdk/mcp-apps-in-chatgpt): in chat, full screen, or a small floating window |

- **Plans:** Anthropic announced the side panel on [10 November 2026](https://claude.com/blog/interactive-connectors-full-tool) as rolling out to all plans. It needs the new combined Chat and Cowork experience, and [having that doesn't guarantee access](https://claude.com/docs/connectors/building/mcp-apps/getting-started.md).
- **Before we're listed in Claude's directory:** customers add us by URL, on any plan. [Free allows one such connector](https://claude.com/docs/connectors/custom/add-unlisted.md). A [prefilled install link](https://claude.com/docs/connectors/building/directory-vs-custom.md) makes this easier.

## Confirmed: what the editor can do in Claude

- **Play video from our server:** allowed if we declare our video address in [`resourceDomains`](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines), which covers media. A player's own [full-screen button should be expected to fail](https://claude.com/docs/connectors/building/mcp-apps/embedded-sites.md).
- **Open beside the chat:** our server can ask for this with `preferredDisplayMode`. Claude tries once.
- **Button that talks to Claude:** yes, but the user [must allow or send the message](https://claude.com/docs/connectors/building/mcp-apps/send-messages.md) unless they already agreed. A "Keep this bit" button can instead call our server directly, with [no approval prompt](https://claude.com/docs/connectors/building/mcp-apps/app-tools.md).
- **Claude acting on the open editor:** possible through ["app tools"](https://claude.com/docs/connectors/building/mcp-apps/app-tools.md), but not for every account. Claude asks approval unless the user chose "Always allow". Each call has 45 seconds.
- **Refresh while Claude works:** the view may hold a live connection (WebSocket) to addresses in [`connectDomains`](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines).
- **Trap:** each call to a tool with a screen [opens a new view](https://claude.com/docs/connectors/building/mcp-apps/display-modes.md), which can replace the open one. So only `open_editor` should have a screen. Cut, caption and zoom tools should only change the project on our server.

## Confirmed: the awkward parts

- **Files attached to the chat won't reach us at launch.** Claude's file transfer is in beta, [for directory listings only, with approved hosts](https://claude.com/docs/connectors/building/files.md).
- **Saving the finished video:** Claude's in-app download needs [the whole file's data and refuses links](https://claude.com/docs/connectors/building/mcp-apps/download-files.md). Use a download page on our site.
- **Don't just embed our website in the panel.** That is blocked for basic ("Community") directory listings and [limited for connectors added by URL](https://claude.com/docs/connectors/building/mcp-apps/embedded-sites.md). Ship the editor as its own bundled page.
- **Payments stay on our site.** Purchases inside these views [aren't supported](https://support.claude.com/en/articles/13454812-use-interactive-connectors-in-claude.md).
- **Directory rule:** connectors that [generate images, video or audio with AI](https://claude.com/docs/connectors/building/review-criteria.md) aren't accepted. My reading is that cuts and captions are fine, but AI voices, music or b-roll would be risky.

## What users report

- [Views not appearing in Claude](https://github.com/modelcontextprotocol/ext-apps/issues/671): opened in May 2026, still open, latest report 23 November, no maintainer reply. Some fixed it by bundling all code into the page. Others found no fix. This is the biggest risk.
- [Black video player](https://github.com/modelcontextprotocol/ext-apps/issues/903) (December 2026): seen in GitHub Copilot Desktop when video is passed through MCP as a blob. Streaming by normal web address should avoid that cause (guess).
- [ChatGPT video breaks](https://community.openai.com/t/bug-video-breaks-when-switching-display-modes-inline-pip-in-mcp-app/1381360) when switching between floating and in-chat modes (May 2026). No fix shown.

## Rust

- The official SDK, `rmcp`, is at [3.15.0](https://crates.io/crates/rmcp). Its [README](https://github.com/modelcontextprotocol/rust-sdk) points to a separate add-on, [`rmcp-apps`](https://docs.rs/rmcp-apps/latest/rmcp_apps/).
- `rmcp-apps` is third-party, at 0.1.5, with only [about 3,400 downloads](https://crates.io/crates/rmcp-apps). It covers the server side and can check whether a customer's app supports views.
- The editor screen is still web code (HTML/JavaScript) using the official `ext-apps` package.

## ChatGPT

- It adds its own [file upload and library picker](https://developers.openai.com/apps-sdk/reference).
- Who can add an unlisted connector is unclear. [Developer docs](https://developers.openai.com/api/docs/guides/developer-mode) include Plus and Pro, while the [help page](https://help.openai.com/en/articles/12584461-developer-mode-apps-and-full-mcp-connectors-in-chatgpt) lists only Business and Enterprise/Edu. The help page says web only.
- Treat it as a second step, after Claude.

## Best fallback

Every tool result should include plain text plus a private project link, such as "Removed 14 pauses. Watch: link". The link opens the same live editor in a browser tab.

Competitors already work this way. [invideo](https://invideo.io/mcp/) sends a link to a browser editor where you watch the agent's edits appear. [Kapwing](https://www.kapwing.com/help/about-the-kapwing-mcp/) uses project links, plus an embedded uploader in some setups. So "watch Claude edit live" is not new. An editor inside Claude might be, but I didn't check every rival.

## Guesses to test on day one

1. A file picker in the view can upload straight to our storage. I found no Claude-specific proof. Upload on our website is the safe default.
2. Video plays and skips smoothly on iPhone and Android.
3. The live connection survives a long editing session.

## Suggested plan for 23 December

1. Build the web editor: upload, preview, live updates, undo, download.
2. Build Claude's tools, which edit the same saved project.
3. Put a small version in Claude: player, list of cuts, "keep this" buttons. Skip the full timeline.
4. Before step 3, spend half a day testing a bare video player in Claude on a Free and a Pro account, across web, desktop and phone. If it fails, launch with the link and add the panel later.

## files
**Answer:** Use our own upload page, opened from a link Claude gives them, sending the video straight to cloud storage. Return a finished MP4 they save and post to TikTok themselves.
**Can files attached in a Claude chat reach us?** Not at launch. The feature exists in beta, but only for directory-listed connectors with approved storage hosts, and it caps at 400 MB per attachment. A 2 GB video won't fit.
**Desktop extension:** best for privacy and storage cost, but it leaves out phone-only users. Make it version two.

## Chat attachments (confirmed)
- Anthropic's beta lets Claude send files to connectors. It [excludes custom connectors](https://support.claude.com/en/articles/18534325). Limits are 400 MB per attachment and 500 MB total. It is rolling out on paid plans, with Free to follow.
- Anthropic must [approve our storage hosts, and we must be listed first](https://claude.com/docs/connectors/building/files.md). A chat upload also has about 200 seconds in total.
- Claude's [upload page](https://support.claude.com/en/articles/8241126-upload-files-to-claude.md) lists documents and images, not video. [Filmit](https://filmit.io/blog/can-claude-edit-videos) (a vendor, December 2026) says chat does not accept MP4s for editing.

## Getting 2 GB in

| Way | Works on phone? | Main problem | Verdict |
|---|---|---|---|
| Our upload page | Yes, in the browser | Slow; may stop if the phone locks | **Build first** |
| Google Drive / Dropbox | Yes, if already there | Often means uploading twice | Second |
| Our own phone app | Best | Too much for one week | Later |
| Program on their computer | No | Video must first get from phone to computer | Version two |

**Upload page**
- Competitors do similar things. OpusClip's connector has a tool that [creates an upload link](https://help.opus.pro/api-reference/claude-connector.md). Kapwing has an [embedded uploader that takes up to 5 GB](https://www.kapwing.com/help/about-the-kapwing-mcp/).
- My arithmetic: 2 GB takes about 14 minutes at 20 Mbps upload, or 27 minutes at 10 Mbps.
- Send it in pieces. Cloudflare R2 supports [multipart uploads, where only failed pieces are retried](https://developers.cloudflare.com/r2/objects/upload-objects/).
- iPhone trap: people report that Safari [compresses videos picked from Photos, and some lose sound](https://developer.apple.com/forums/thread/731042). Picking the same video through Files avoids it. Those posts are from 2023–24, so test on a current iPhone.
- Guess: uploads pause when the phone locks or the person switches apps. I found no solid Safari source. Show "keep this screen open" and make resuming work.

**Can the uploader sit inside Claude?**
- Interactive views can [contact web addresses we declare](https://claude.com/docs/connectors/building/mcp-apps/design-guidelines.md), and they run on phones too. So an in-chat upload button looks possible, but I found no document confirming file picking inside Claude's phone apps.
- The safe fallback is a [link that opens our page](https://claude.com/docs/connectors/building/mcp-apps/external-links.md). Custom connectors show a confirmation first.
- The beside-the-chat panel is web and desktop only, and [not available to every account](https://claude.com/docs/connectors/building/mcp-apps/display-modes.md).

**Drive and Dropbox**
- Google: ask only for access to files the person picks (`drive.file`). It is [non-sensitive](https://developers.google.com/workspace/drive/api/guides/api-specific-auth). Full Drive access is restricted, and can require a security assessment when data touches our servers.
- Google's picker [can't run in an embedded app window](https://developers.google.com/workspace/drive/picker/guides/desktop-mobile-picker), so put it on our web page.
- Dropbox's picker [needs no production approval](https://docs.dropboxapi.com/dropbox-api/docs/pre-built-components/chooser). Its direct links die after four hours, so copy the file immediately.

## Back out to TikTok
- **Launch:** a download button on our web page, then they post it themselves. Don't rely on saving from inside Claude: that route needs the [whole file packed into the request](https://claude.com/docs/connectors/building/mcp-apps/download-files.md), which looks wrong for large video (my judgement).
- **Next: send to TikTok drafts.** TikTok [notifies the user, who finishes the post in TikTok](https://developers.tiktok.com/doc/content-posting-api-get-started-upload-content). It needs approval for `video.upload`, and allows five unposted drafts per 24 hours.
- **Later: direct posting.** Before TikTok's audit, it is limited to [five users a day, private accounts and private posts](https://developers.tiktok.com/doc/content-sharing-guidelines).
- TikTok says app review takes [several days to two weeks](https://developers.tiktok.com/doc/getting-started-faq). One vendor logged [three rejections over three weeks](https://postwire.io/platforms/tiktok/approval/) before approval in July 2026. Don't promise this for December 23.
- TikTok accepts [up to 4 GB and recommends H.264 MP4](https://developers.tiktok.com/doc/content-posting-api-media-requirements). It also [bans app-added watermarks](https://developers.tiktok.com/doc/content-sharing-guidelines) on content shared this way, so a "made with us" logo on free videos would break the rules.

## Desktop extension
**What it is:** a small installable file that runs our editor on the customer's computer, inside the Claude desktop app.

**Confirmed**
- It [installs with a double-click on Mac or Windows](https://claude.com/docs/connectors/building/mcpb.md) and can read local files.
- It supports [compiled programs and a folder picker](https://github.com/modelcontextprotocol/mcpb/blob/main/MANIFEST.md), so Rust should fit. Anthropic strongly recommends Node.js.
- The directory [no longer accepts these files](https://claude.com/docs/connectors/building/mcpb.md). Customers would download it from our site. The alternative is a plugin, but a plugin's local server [doesn't run in chat](https://claude.com/docs/connectors/building/what-to-build.md).
- Local servers [can't embed our website](https://claude.com/docs/connectors/building/mcp-apps/embedded-sites.md) in the editor view.

**Phone users:** there is no phone install. Claude's phone app can reach files on a computer that is [awake with Claude Desktop open](https://support.claude.com/en/articles/13947068). I found nothing confirming that extensions work that way.

**Cost**
- Storage and editing cost us almost nothing, because their computer does the work.
- Guesses: slow laptops will struggle, support requests will rise, and we'd still need an online check for paid accounts.
- The cloud version is cheap to store. R2 costs [$0.0185 per GB a month with free downloads](https://developers.cloudflare.com/r2/pricing/), so 2 GB is about 4 cents a month, or 1 cent if deleted after a week. Processing video will probably cost more than storing it.

**Privacy**
- The full video can stay on their computer. Don't say "nothing leaves your computer": any transcript or still frames Claude sees go to Anthropic.
- For the cloud version, promise automatic deletion (say, seven days) and a delete-now button. Strip location data from finished videos.

**Already free:** [claudeclip](https://github.com/gulkoa/claudeclip) does local editing through Claude. Its setup involves config files or commands, so easy installation is our opening.

## Build by December 23
1. Claude calls `start_project` and returns a private upload link.
2. A phone-friendly page uploads in pieces, resumes, and shows progress.
3. Claude checks whether the video has arrived, then edits a small preview copy.
4. The final MP4 comes from the original, with a download button.
5. Cap files at 2 GB and delete automatically.

**Test first, on a real iPhone and Android:** a 2 GB upload with the screen locking midway, sound surviving, and the uploader opening inside Claude's phone app.

**Gap:** I found little recent first-hand user feedback on large phone uploads. Try it with five real creators before building further.


## rules
**Yes, probably allowed on both, if you only cut and arrange the person's own footage and generate nothing with AI.**
**Claude's written rule does name "video editing" as banned, but Anthropic has verified at least three video editors. Copy their limits and ask Anthropic in writing.**
**ChatGPT has no media ban that I found, but you can't sell your subscription inside it. The bigger legal risks are clipping other people's videos, and recognising faces or voices.**

## Claude directory
**Confirmed.** [Policy, dated October 27, 2026](https://support.claude.com/en/articles/13145358-anthropic-software-directory-policy), section 4, "Unless otherwise expressly permitted by us in writing":
> "Software that uses AI models to generate images, video, or audio content."

The examples include:
> "Video generation models (text-to-video, video extension using AI, **video editing**, video-to-video, audiovisual generation)"
> "Audio and voice models (speech-to-speech/native audio models, text-to-speech, music models)"

**Precedent (confirmed).** These are marked "Anthropic verified":
- [Cardboard](https://claude.com/marketplace/connectors/cardboard), added October 2026. It makes "an edit you can watch, change and export right in the chat". That is very close to this idea.
- [Descript](https://claude.com/marketplace/connectors/descript), added May 2026.
- [OpusClip](https://claude.com/marketplace/connectors/opusclip), added August 2026.

**The line they drew (confirmed).** [OpusClip's docs](https://help.opus.pro/api-reference/claude-connector.md): "The Claude Connector does not support media generation. It exposes no image, video, or audio generation tools, and no dubbing, eye-contact correction, or AI upscale." Those tools sit on a separate server. [Descript](https://www.descript.com/blog/article/mcp-connectors) also leaves out generation, voice cloning and dubbing.

**My reading (guess).** "Video editing" here means AI models that make new pixels, not cutting with ordinary software.

| Likely fine | Leave out |
|---|---|
| Cuts, crops, zooms, speech-to-text captions, licensed music | AI b-roll, AI music, AI voices, dubbing, eye-contact fixes, upscaling |

**Other points**
- Listing: Anthropic [scans submissions automatically](https://claude.com/docs/connectors/building/submission) "and, by default, lists it as a Community connector". Some also get human review, and those times vary, so don't count on a listing by December 23.
- Fallback: a [custom connector](https://claude.com/docs/connectors/building/directory-vs-custom) is added by web address, without directory review.
- Uploads: the [checklist](https://claude.com/docs/connectors/building/review-criteria) says "Don't query Claude's memory, chat history, conversation summaries, or user files". Safest is uploading in your own editor.

## ChatGPT
**Confirmed.** I found no media-generation ban in the [app rules](https://developers.openai.com/apps-sdk/app-submission-guidelines). Descript and OpusClip are [reported as listed](https://www.opus.pro/blog/best-ways-to-edit-videos-in-claude-or-chatgpt) (a competitor's page). CapCut's plugin is [reported live in the US](https://letsdatascience.com/news/capcut-launches-video-generation-and-editing-plugin-inside-c-8f954181).

The catch is payment:
> "Selling digital products or services—including subscriptions, digital content, tokens, or credits—is not allowed, whether offered directly or indirectly (for example, through freemium upsells)."
> "Users may sign in to an existing paid account… Plugins must not display subscription plans, initiate new subscriptions, or promote upgrades."

So people must pay on your website first.

Also: "Only use content or intellectual property that you own or have permission to use."

## Music
- **TikTok:** "[Businesses cannot use the general music library for commercial usage.](https://ads.tiktok.com/help/article/commercial-music-library)"
- **Facebook/Instagram:** "[Use of music for commercial or non-personal purposes in particular is prohibited](https://www.facebook.com/legal/music_guidelines)" without the right licences.
- **Guess:** sponsored posts are the danger for your users.
- **Do:** launch with no music, or with a small library whose licence covers your customers' paid posts.

## Clipping other people's videos
This is the worst fit with "earn money".
- **YouTube pay rules:** [reused content](https://support.google.com/youtube/answer/1311392?hl=en) is material repurposed "without adding significant original commentary, substantive modifications, or educational or entertainment value". Also: "This policy applies even if you have permission from the original creator."
- **Reach:** on October 1, YouTube [reportedly](https://ppc.land/re-uploaded-shorts-lose-reach-as-youtube-favours-original-clips/) began reducing reach for re-uploaded Shorts.
- **Fetching from links:** [YouTube's terms](https://www.youtube.com/t/terms) say you may not "access, reproduce, download…" content except as authorised. OpusClip accepts YouTube links, but that doesn't make it safe for you.
- **Do:** uploads only, with an "I own this or have permission" tick box.

## ffmpeg and codecs
**Confirmed.** [FFmpeg](https://www.ffmpeg.org/legal.html) is LGPL, but with optional GPL parts, "the GPL applies to all of FFmpeg". Its checklist names libx264 as GPL.

The [GPL FAQ](https://www.gnu.org/licenses/old-licenses/gpl-2.0-faq.en.html) "permits anyone to make a modified version and use it without ever distributing it to others".

**My reading:** running ffmpeg only on your server is fine for a paid service. Shipping it to users, including inside the web page, triggers source-sharing duties. Never use `--enable-nonfree` in anything you ship.

**Patents are separate.** FFmpeg warns commercial users: "You might have a problem here." New H.264 streaming licences [reportedly](https://www.streamingmedia.com/Articles/News/Online-Video-News/H.264-Streaming-Fees-What-Changed-Whos-Affected-and-What-It-Means-173935.aspx) run from $100,000 to $4.5 million a year. I couldn't open the official fee sheet or confirm a free tier for small services. **Guess:** low early risk for an export tool; ask Via LA before growing.

## Storing footage
- Claude requires "a clear, accessible privacy policy link explaining data collection, usage, and retention". Its docs say "[Missing or incomplete privacy policies result in immediate rejection](https://claude.com/docs/connectors/building/submission)."
- US copyright protection for hosts applies "[only if the service provider has designated an agent](https://www.law.cornell.edu/uscode/text/17/512)" for complaints. Registration costs [$6 and lasts three years](https://www.copyright.gov/dmca-directory/faq.html). You also need a takedown process.
- **Do (my advice):** private links, automatic deletion, a delete button, no training on footage.
- I did not research European privacy law.

## Faces and voices
- [Illinois law](https://www.ilga.gov/Documents/legislation/ilcs/documents/074000140K15.htm) covers voiceprints and face-geometry scans. You need a public retention policy, written notice and "a written release executed by the subject". That means the person filmed, not just your customer.
- Damages are "[$1,000](https://www.ilga.gov/Documents/legislation/ilcs/documents/074000140K20.htm)", or "$5,000" if reckless (or actual damages, if greater).
- Editing tools do get sued: [Vimeo's Magisto](https://www.classaction.org/news/vimeo-hit-with-illinois-bipa-class-action-lawsuit-over-magisto-apps-facial-recognition-technology) over faces, [Adobe in May 2026](https://www.loevy.com/wp-content/uploads/2026/05/001.Dorcus-v-Adobe-Complaint.pdf) over voice tools. These are allegations.
- **Do:** plain speech-to-text with no "who is speaking". Use manual or centre zooms, not face tracking, in version one.
- YouTube requires [AI disclosure](https://support.google.com/youtube/answer/14328491?hl=en) when an edit "Makes a real person appear to say or do something they didn't do". Captions and colour fixes are exempt. **Guess:** a cut that changes someone's meaning could cross this line.

## Before December 23
1. Email mcp-review@anthropic.com: "We cut, caption and arrange users' own uploads with ordinary software. No AI-generated media. Does 4.B.a apply?"
2. Launch as a custom connector; submit to the directory in parallel.
3. Take payment only on your website.
4. Get a lawyer to check your terms, privacy policy and patent position.

**Gap:** I found no first-hand accounts of video connectors being rejected.


## pain
**Answer**
1. **Most hated:** going through raw footage (cutting pauses and mistakes, choosing what stays), then fixing captions. Captions get the most complaints I could count. The order is my judgement.
2. **What they pay:** about $10-40/month for apps, and roughly $50-150 per video for a human editor.
3. **Who to serve first (my guess):** people who record themselves talking and sell something, meaning coaches, small business owners and video podcasters. Not gamers.

**Limits**
- Reddit blocked my tools, so I read no Reddit threads directly. Reddit figures below are secondhand, from companies selling editing.
- I counted words in 1,680 US App Store reviews of CapCut, Captions, OpusClip, InShot and Edits. All date from the last 6 months, and 714 were 3 stars or lower.
- These reviews show where tools fail, not which chore people hate most. The counts are rough keyword matches and include some false hits.

**Ranking**

| Rank | Job | Low-star reviews mentioning it (of 714) | Confidence |
|---|---|---|---|
| 1 | Cutting silences and mistakes | 11 | Medium: few complaints, but strong quotes |
| 2 | Fixing captions | 61 (22 without the Captions app) | High |
| 3 | Picking the good parts | 1 | Medium: shows up as praise and in time costs |
| 4 | Exporting | 60 | High, but mostly paywalls and bugs |
| 5 | Sound and music | 53 | Low: many are app bugs |
| 6 | Resizing | 14 | Medium |
| 7 | Extra footage | 4 | Low |
| 8 | Zooms | 4 | Low |
| 9 | Thumbnails | 0 | Low: these apps rarely make them |

By count alone, captions and export come first. I moved silences and picking up because of the quotes and hours below.

**In their own words**

*Silences and captions*
- "90% of my editing are those 2 features" (auto cut and auto captions): jaegger25, Dec 4, [Edits](https://apps.apple.com/us/app/id6738967378)
- "Tried to cut silences, cut words instead": Ruby Christine, Jun 16, [Captions](https://apps.apple.com/us/app/id1541407007)
- "i waste so much time on every video manually doing them" (captions): ably89, Nov 16, [Edits](https://apps.apple.com/us/app/id6738967378)

*Picking the good parts*
- "for finding the moments worth posting, it works": Staffofofo, Dec 7, [OpusClip](https://apps.apple.com/us/app/id6743615403)
- "at least 50 kills and 2 usable clips": a Fortnite player, Aug 6, [OpusClip](https://apps.apple.com/us/app/id6743615403)
- "It's mostly the decision making that slows me down": Rohan Chaubey, about 2 years old, [Product Hunt](https://www.producthunt.com/p/general/what-do-you-hate-the-most-when-it-comes-to-editing-your-videos-for-youtube-tiktok)

*Export*
- "A WHOLE HOUR FOR NOTHING" (hit a paywall at export): Nov 30, [Captions](https://apps.apple.com/us/app/id1541407007)

**A warning for a chat-driven editor**
People already dislike editing only by chat:
- "anytime you want edit something you have to type a prompt into the AI and it takes about five minutes": hardan99, Jul 7, [Captions](https://apps.apple.com/us/app/id1541407007)
- Another said dragging a clip's edge would be "infinitely better than the loop you get in dealing with the AI chat": mclabop, Sep 28, same app.

So the side-by-side editor needs direct controls: drag, undo and "keep that bit".

Bad automatic cuts are the other trap. One seller's review of 18 Reddit threads found 8 were mainly about [damaged words or deleted speech and laughter](https://vidrush.ai/blog/automate-video-editing), and 5 about pacing.

**Time spent** (Reddit posts, secondhand, some likely older than 6 months)
- [3-4 hours for a basic 10-minute cut; 12-16 hours for one creator doing everything](https://vimerse.com/posts/outsource-video-editing). That creator's own editing fell to 4 hours after handing off the first assembly.

**What they pay: apps** (checked on official pages)
- [Gling](https://www.gling.ai/pricing): $20, $40 or $100/month; half that if paid yearly.
- [OpusClip](https://www.opus.pro/pricing): $15 or $29/month. **The $29 plan already lists an MCP connector.**
- [Descript](https://www.descript.com/pricing): $24, $35 or $65/month; $16, $24 or $50 is probably the yearly rate.
- CapCut Pro: about $20/month. I saw this only in search results.

**What they pay: human editors**
- Median budgets across [257 Reddit job posts](https://umbrellacreators.com/pricing), Nov 2025 to Oct 2026: gaming $50, talking head $110, faceless/documentary about $123, all types $100. An editor selling his services published this, and I couldn't check the data.
- One creator's "sweet spot" was [about $75 per short and $250 per long video](https://vimerse.com/posts/outsource-video-editing).

**Which type is most desperate and has money?** (the ranking is my guess)

1. **Coaches and small business owners who talk to camera.** Video brings them customers, so they can pay before they earn from views. H&L Pest Control says [Captions](https://apps.apple.com/us/app/id1541407007) turns raw footage into ads "without spending hours on it." Another owner, who also makes educational and UGC videos, says it saved "countless hours." I found no good direct quotes from coaches.
2. **Video podcasters.** They were the type named most often in OpusClip reviews. "I value how Opus can take my 30-45 podcast, break it into 30 sec to 2 mins": MVP, LLC, Sep 21, [OpusClip](https://apps.apple.com/us/app/id6743615403). Search summaries put editing at roughly $135-360 per episode. Two cautions: OpusClip already serves them well, and some podcasters in a [99-person survey](https://castos.com/podcast-production-in-2026-what-99-creators-told-us-about-recording-editing-and-video/) barely edit (summary only).
3. **Talking-head YouTubers.** Same pain, but many earn little.
4. **Real estate.** There is money: [$65-327 per listing video](https://echopulse.media/blog/real-estate-video-editing-cost). But walkthroughs rely on pictures rather than speech, so they are harder to cut from a transcript.
5. **UGC ads.** They get paid per video, but the videos are short and free apps may be enough. One UGC creator praised Edits because "Its FREE!"
6. **Faceless.** Decent budgets, but the job is finding or making footage, not cutting raw footage.
7. **Gaming.** Real pain, little money. Estimated median Twitch income is [$84-342/month at 100-500 viewers](https://twitchstatistics.com/how-much-do-twitch-streamers-make), before donations and sponsors. The best moments are often visual, so a transcript misses them.

**What this means for Dec 23 (my opinion)**
- Build one job: upload a talking video, remove pauses and repeated takes, add captions that are easy to fix, and export.
- Show every cut with a one-click "put it back". Don't clip words or laughter.
- State the price and limits before upload, never at export.
- Skip thumbnails, extra footage, music and gaming.
- Test $19-29/month. That matches current app prices and is well under one $110 edit.

**Biggest unknown:** whether these people already use Claude. I found no evidence either way. Before building much, ask 10 coaches or podcasters for raw footage and see if they would pay for the result.

## rivals
**Answer: Many tools already do this. At least ten let Claude edit video, and AskEditor already opens its editor beside the chat in Claude's desktop app, so "Claude edits your video" is not new.**
**Still missing, as far as I found: a working "keep that bit" review screen inside an ordinary claude.ai chat, built for beginners, with a fair price per finished video.**
**What we would do: one job (talking video in, postable short out), show every proposed cut inside the chat with Keep/Cut buttons, and never charge for failures or surprise renewals.**

I read web pages and did not test any of these tools. Trustpilot scores are from 16 Dec 2026. They cover the whole product, not the Claude connection.

## Editors Claude can already drive

| Tool | Price | Does well | Users hate / limits |
|---|---|---|---|
| [AskEditor](https://askeditor.com/docs/mcp/connect) (closest rival) | Free tier plus paid; amounts not found | Its plugin "opens the editor beside the chat" | The beside-chat view is described only for the desktop plugin. I found no user reviews |
| [Descript](https://help.descript.com/api-and-mcp/mcp-claude) | [Free; paid about $16-65/mo](https://www.descript.com/pricing) | Cutting by transcript. A [Buffer tester](https://buffer.com/library/ai-video-tools/) had one prompt cut 64 seconds and add captions | [2.4/5](https://www.trustpilot.com/review/descript.com): credits burned on failed results, surprise renewals, bugs. Buffer's tester said it got her 40% of the way |
| [invideo](https://invideo.io/mcp/) | [Claude editing and watermark-free export free](https://invideo.io/blog/best-video-editors-for-claude-chatgpt-ai-agents/); [plans from $10/mo billed yearly](https://invideo.io/pricing) | Full timeline you watch live | Opens in a separate browser tab. I did not check its reviews |
| [Submagic](https://www.submagic.co/features/ai-assistants) | [$19/$39/$69 monthly](https://www.submagic.co/pricing) | Captions, zooms, music, styles. Finished video plays in the chat | [4.5/5](https://www.trustpilot.com/review/submagic.co), but billing complaints. $19 plan caps videos at 2 minutes. Editing happens through a link |
| [OpusClip](https://www.opus.pro/mcp) | [$15 Starter, $29 Pro; Claude needs Pro](https://www.opus.pro/pricing) | Long video into many shorts, plus posting | [3.9/5](https://www.trustpilot.com/review/opus.pro): renewals, failed clips, slow support |
| [Eddie AI](https://claude.com/connectors/eddie-ai) | [$10 packs, credits don't expire](https://www.cined.com/eddie-ai-overhauled-pay-as-you-go-pricing-editing-from-claude-and-chatgpt-and-an-iphone-app/) | Hours of interviews, multicam. Playable card in ChatGPT | Aimed at people who finish in Premiere or Resolve |
| [Tella](https://help.tella.com/help/integrations/mcp-server) | [$16-24/mo billed yearly](https://www.tella.com/pricing) | Cuts, zooms, layouts, uploads | Reviews not checked |
| [Vyra](https://www.usevyra.com/mcp) | $24/mo with your own Claude | Buffer's tester liked its cuts | Slow cloud files. Vyra itself warns that outside models sometimes say a step is done when it isn't |
| [ChatCut](https://chatcut.io/blog/can-claude-edit-videos) | Free; paid from $25/mo | Real timeline, editing costs no credits | Needs Claude Code, not the normal Claude chat |
| [Palmier Pro](https://www.eesel.ai/blog/palmier-claude) | Editor free | Claude edits the live timeline | Only macOS 26 or later |

Free open-source options also exist, including [OpenChatCut](https://raw.githubusercontent.com/0xsline/OpenChatCut/main/README.md) and [MakeMyClip](https://github.com/MakeMyClip/editor). Both run on your own computer, which is hard for our customer.

## Big names without a Claude connection that I could find

- **CapCut:** It has an [official ChatGPT plugin, US only](https://www.capcut.com/tools/capcut-x-codex), and the page doesn't mention Claude. Third parties put Pro at [about $20/mo](https://www.eesel.ai/en/blog/capcut-pricing). It scores [1.2/5](https://www.trustpilot.com/review/www.capcut.com): repeat charges, features moved behind Pro, failed exports that still use allowance. This is the biggest threat if it comes to Claude.
- **Captions (Mirage):** [About $10-30/mo for ordinary users](https://www.toolsurf.com/captions-pricing-2026/) (third-party source; official pages conflict). Complaints are [bugs and price](https://ca.trustpilot.com/review/captions.ai).
- **Higgsfield:** It does connect to Claude, but [rivals' reviews](https://pollo.ai/hub/higgsfield-mcp-review) say it makes new footage rather than editing yours. It scores [3.9/5](https://www.trustpilot.com/review/higgsfield.ai), with complaints about expiring credits and cost.

## What is still missing

**Confirmed**
1. **The building block exists.** Claude's web and desktop apps can show [interactive screens inside the chat](https://modelcontextprotocol.io/docs/extensions/apps), and those screens can send clicks back to our server.
2. **Billing anger is the most repeated complaint.** It shows up for Descript, CapCut, OpusClip and Submagic: renewals without warning, hard cancellation, credits lost on failures.
3. **First drafts still need a person.** Descript's 40% verdict and ChatCut's own "expect to give at least one note" both say so. Fast correction matters as much as the first cut.

**My guesses**
1. **Nobody has an editable cut list inside a normal claude.ai chat.** I found players, links and side-by-side apps, but not this. Several vendor pages simply don't say, so sign up for AskEditor, Submagic and Descript and check before claiming it.
2. **Beginners are underserved.** Most tools show a full timeline or hand off to professional software. Submagic is the simplest and the strongest rival for our customer.
3. **No tool I read explains its cuts as a simple list**, such as "I removed this because you said it twice."

## What we would do that they do not

1. **Keep/Cut cards in the chat.** Each removed piece shows its words, the reason and a play button. "Keep that bit" restores it immediately. This is the product.
2. **One promise:** "Send a talking video, get one ready to post." No timeline to learn.
3. **Price per finished video.** Show the price first, charge only when the export works, no expiring credits and no auto-renewal. Put this on the front page, because it answers the angriest reviews directly.
4. **Remember taste.** Save caption style, pace and "never cut my jokes" between videos. This is a later step, and Submagic already offers styles.

**Don't compete on** number of tools, AI-made footage or cheap basic cutting. invideo already gives Claude editing away free.

## For the 23 December version

Seven days is enough only for something narrow (my judgement): one talking clip under about 5 minutes, silence and repeat removal, captions, vertical crop, Keep/Cut cards, export. Leave out music, multicam, posting and long-video clipping.

**Verdict:** Worth building only if the Keep/Cut screen feels clearly better than AskEditor and Submagic. Without it, we are roughly the eleventh tool on this list. Test first: give five small creators the same clip in Submagic and in a rough version of ours, and see which one they would pay for.

## What I could not find

- Reddit threads from real people using Claude to edit. Most "how well it works" claims come from sellers; Buffer is the main hands-on exception.
- AskEditor's prices or user numbers.
- How large an upload can go through a normal Claude chat. Test this on day one, because raw phone footage is big.

## engine
**Answer: Have Rust run the ffmpeg program, pay for speech to text, draw captions with ffmpeg's built-in subtitle engine (libass), and preview cuts by making the browser skip the removed parts.**
**My estimate is about $0.20 for a 10 minute 1080p video and $0.60 to $1.15 for a one hour podcast, before Stripe fees, support and free users.**
**Processing is cheap. The hard part is clean cuts: choosing the right take and not leaving half an "um".**

"Confirmed" means I read it on the linked page or measured it. "Guess" is my judgement.

## 1. Cutting engine: run ffmpeg as a separate program
- **Confirmed:** A [July 2026 review of Rust media crates](https://dev.to/yeauty/the-state-of-media-processing-in-rust-2026-what-each-crate-actually-covers-2k2c) says running the ffmpeg program is right when a file goes in and a file comes out. It calls `ffmpeg-next` mostly maintenance-only. The author maintains a rival crate.
- **Confirmed:** [ffmpeg-sidecar](https://docs.rs/crate/ffmpeg-sidecar) wraps the program from Rust and avoids the painful library builds.
- **Guess:** No pure Rust library can replace ffmpeg here by 23 December.
- **Design:** Claude never writes ffmpeg commands. It changes a saved list ("keep 4.2s to 9.8s, zoom here"), and Rust turns that list into one command. Undo and "keep that bit" become simple list changes.
- **Legal:** Using libx264 makes the whole ffmpeg build GPL, and ffmpeg warns that commercial products may face patent fees ([ffmpeg legal page](https://ffmpeg.org/legal.html)). Get advice before growing.

## 2. Speech to text: pay for it

| Option | Price per hour | "Um" and repeated takes |
|---|---|---|
| [AssemblyAI 3.7](https://www.assemblyai.com/pricing) | $0.21, +$0.02 for speaker labels | [Keeps fillers, repeats and false starts by default](https://www.assemblyai.com/docs/pre-recorded-audio/include-filler-words) |
| [ElevenLabs Scribe v2](https://elevenlabs.io/pricing/api) | $0.20 | [Removing them is an optional setting](https://elevenlabs.io/docs/overview/capabilities/speech-to-text), so kept by default (inferred) |
| [Deepgram Nova-3](https://deepgram.com/pricing) | $0.26 | [Drops "um" and "uh" unless you set `filler_words=true`](https://developers.deepgram.com/docs/filler-words) |
| [Groq Whisper turbo](https://console.groq.com/docs/speech-to-text) | $0.04 | Whisper weakness, below |
| whisper-rs on our server | About $0.07 to $0.25 of CPU (guess) | Same weakness |

- **Confirmed:** Whisper [drops many fillers and repeats](https://arxiv.org/html/2408.16589v1). CrisperWhisper fixes much of this, but its [licence is non-commercial](https://huggingface.co/nyrahealth/CrisperWhisper).
- **Confirmed:** whisper-rs has [a setting for finer word timing](https://docs.rs/whisper-rs/latest/whisper_rs/struct.WhisperContextParameters.html). Timing does not bring back words it never wrote down.
- **Not found:** An independent "um" accuracy test of the paid services. General scores don't help, because [one major benchmark ignores fillers](https://artificialanalysis.ai/articles/aa-wer-v2).
- **Pick:** Start with AssemblyAI 3.7 and test Scribe v2 on the same 10 real clips. The open-source Claude editor [video-use](https://github.com/browser-use/video-use) uses Scribe.

**Repeated takes:** No service above chooses the best take. Claude reads the timed transcript and picks (guess: works well for scripted talk, less well for rambling).

**Clean cuts:** In [this Descript thread](https://feedback.descript.com/feature-requests/p/filler-words-dont-ignoreremove-unless-they-can-be-cleanly-removed), a September 2026 podcaster reports audible leftovers, with 100+ fillers per episode needing hand fixes. So:
- Move each cut to the nearest quiet point.
- Add a 30 ms fade, as video-use does.
- Leave the "um" in if no clean cut exists.

## 3. Captions that look good
- **Confirmed by my test:** libass drew bold outlined text with the current word in yellow. I also scripted a pop effect, but checked only one still frame.
- **Guess:** Three polished styles beat twenty weak ones.
- **Later:** [Remotion](https://www.remotion.dev/docs/license/pricing) allows fancier animation and is free for companies of up to 3 people. It adds a second, non-Rust system.

## 4. Instant preview
- Make one small 720p copy after upload, with a keyframe every second.
- The page plays that copy and jumps over removed parts. Zooms and captions are drawn on top. A cut is just a list change, so nothing renders until export.
- **Guess:** Simple jumping may hitch slightly at cuts. Two alternating video players should hide most of it. [Mediabunny](https://github.com/Vanilagy/mediabunny) is a later upgrade.
- **Confirmed:** Claude can show an app [in a side panel](https://claude.com/docs/connectors/building/mcp-apps/display-modes.md), but not for every organization or conversation.
- **Confirmed:** Embedding our own website in that panel is [blocked for Community listings and limited for custom connectors](https://claude.com/docs/connectors/building/mcp-apps/embedded-sites.md). Build the preview inside the app view instead, and list the video host in [`resourceDomains`](https://apps.extensions.modelcontextprotocol.io/api/interfaces/app.McpUiResourceCsp.html).
- **Test on day one:** Does video actually play inside Claude's panel? I did not test this. Keep the same editor on our web page as backup.

## 5. Where to run it
- **Files:** Cloudflare R2. [$0.0185 per GB-month, free downloads](https://developers.cloudflare.com/r2/pricing/). The browser uploads straight to it.
- **Rust server:** any small always-on machine.
- **Video jobs:** [Modal](https://modal.com/pricing), billed per second. Four physical cores (8 vCPU) plus 8 GB works out to about $0.25 an hour, with $30 free each month. Check for surcharges.
- **Alternative:** A Hetzner 8 vCPU machine costs [about $0.24 an hour in the US](https://sparecores.com/server/hcloud/ccx33), but [Hetzner's page](https://www.hetzner.com/cloud/general-purpose) showed these as unavailable.

## 6. Cost
**Measured:** On an i5-13600K limited to 8 threads, each minute of synthetic 1080p footage, with cuts, zooms and captions, took:
- 9.7s for the preview copy
- 12.4s for a fast export
- 37.2s for a higher quality export

I doubled these for cloud machines (guess).

| | 10 min video | 1 hour podcast |
|---|---|---|
| Speech to text | $0.035 | $0.23 |
| Preview copy + 2 high quality exports | $0.12 | $0.71 |
| Five 1-minute clips | none | $0.03 |
| Storage, 30 days | $0.04 (2 GB) | $0.15 (8 GB) |
| Downloads | $0 | $0 |
| **Total** | **about $0.19** | **about $1.12** |

- Fast exports cut the podcast's $0.71 to about $0.29. Deleting files after 7 days saves about $0.11 more. That gives the $0.60 low end.
- File sizes use Apple's [70 to 105 MB per minute of 1080p](https://support.apple.com/127765).
- 4K has four times the pixels, so expect roughly $0.55 per 10 minutes (guess).
- Extra podcast cameras add preview and storage cost.
- Claude's thinking should fall under the customer's own Claude plan (assumption).
- Stripe's fixed fee per charge (about $0.30 from memory, unchecked) can exceed the processing cost. Sell monthly plans or bundles, not single videos.

**Waiting time (guess):** A fast export takes about 4 minutes for 10 minutes of footage and 25 for an hour. Run it in the background and let Claude check progress.

## For 23 December
- **Build:** 1080p, one camera, up to 20 minutes, transcript cuts, three caption styles, simple zooms, one music track, fast export.
- **Skip:** 4K, multiple cameras, self-hosted Whisper, Remotion.
- **Biggest risks:** video playing inside Claude's panel, then cut quality on real, messy speech.