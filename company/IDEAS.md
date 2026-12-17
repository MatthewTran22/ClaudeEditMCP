# All 16 ideas

In the order they were pitched. Not ranked.

# Real-world actions

## 1. ProofMail (certified mail from chat)

Claude drafts the cancellation, deposit-demand or dispute letter. ProofMail prints it and sends it by USPS Certified Mail with an electronic return receipt, then reports tracking back in chat.

- **You'd say:** Planet Fitness won't let me cancel online. Write a cancellation letter for membership #12345 and send it certified to the corporate address with a return receipt.
- **Why the AI can't do it alone:** It has a physical side effect and creates legal proof of sending. That means a USPS certified tracking number and a return receipt the LLM cannot produce. USPS.com can't sell certified mail entirely online (https://www.theletterpilot.com/guides/certified-mail-cost-2026).
- **Price:** $17.99 per certified letter with electronic return receipt, $13.99 without. Packs of 3 for $44.
- **Costs and margin:** Cost is about $8.20–11.54 at LetterStream with return receipt, or roughly USPS $5.55 + ERR $2.91 + postage + print through Lob. Stripe takes about $0.82. Net is about $5–8 per letter (30–45%). Packs spread the $0.30 Stripe fixed fee.
- **Built on:** Lob letters with the certified and return-receipt add-on (check that the add-on is available on pay-as-you-go). LetterStream as a fallback (https://letterstream.com/certified-mail). Lob US address verification. Cloudflare Workers, workers-oauth-provider and D1. Stripe Checkout with a webhook.
- **How people find it:** Claude custom connector URL first, then directory submission. Physical goods, so it is eligible for ChatGPT's external checkout in the long run. Seasonal January hooks: gym cancellations, security-deposit demands after move-out, holiday-purchase disputes. Post in r/PlanetFitness, r/Tenant and r/personalfinance, plus a Show HN with a 30-second demo.
- **Days to build:** 4
- **Risks:** Abuse such as harassment or fake legal notices. Mitigate with a mandatory real sender return address, Lob address verification, content moderation, a per-user cap (3/day) and no anonymous sending. Unauthorized-practice-of-law optics: market it as a mailing service, not legal advice. Lob may suspend for content, and certified-mail support on pay-as-you-go is unverified, so check on day 1. Lost-mail customer support. Stripe's first payout takes 7–14 days.
- **Investor judge's objection:** Hosted certified-mail MCPs already exist: Mailsnail (~$8.83, or $11.83 with return receipt), Mailbox.bot, Piloxa, Dulypost, PostalForm and MailStream (https://mcpservers.org/servers/mailsnail-dev-setup, https://mcpservers.org/servers/piloxa-com-send-a-certified-letter-online). At $17.99 you are the most expensive me-too. Lob certified on pay-as-you-go is unverified, and people send a cancellation letter once a year.
- **Engineer judge's objection:** Not novel. Certified-mail MCPs already exist: Piloxa (https://mcpservers.org/servers/piloxa-com-send-a-certified-letter-online), MailSnail, PostGrid MCP and mailbox.bot. Lob does support extra_service=certified_return_receipt (https://help.lob.com/print-and-mail/building-a-mail-strategy/certified-mail-or-registered-mail), but Lob account and content review plus Stripe payout delays eat the 6 days. It is also a magnet for harassment, fake legal notices and UPL complaints.

## 2. FaxDesk (send a fax from chat)

Send a PDF or a Claude-drafted cover sheet plus document to any US fax number: doctors, pharmacies, insurers, HR and government agencies. Delivery confirmation comes back in chat.

- **You'd say:** Fax this signed records-release form to Dr. Patel's office at 555-201-3344 with a cover sheet saying it's from Jane Doe, DOB on file, re: transfer of records.
- **Why the AI can't do it alone:** The LLM has no telephony and cannot reach a fax machine. The pain is real: consumers pay $2.75–3.29 per fax online or $1.89–7 per page in stores (https://faxitonce.com/alternatives, https://mfax.to/blog/how-much-does-it-cost-to-send-a-fax/).
- **Price:** Pack of 5 faxes for $9.99, or 15 for $24.99. A fax is up to 10 pages.
- **Costs and margin:** Telnyx cost is about $0.05–0.10 per fax including transmission. A $9.99 pack nets about $9.40 after Stripe, so about 90% margin. Low volume per user, so revenue comes from many small packs.
- **Built on:** Telnyx Programmable Fax at $0.007/page (https://telnyx.com/pricing/fax-api). R2 for files, auto-deleted after 24h. Claude-drafted documents are rendered to PDF in the Worker (pdf-lib). Stripe credits.
- **How people find it:** Claude connector. SEO landing page for 'fax from ChatGPT' and 'fax from Claude'. Posts in r/ClaudeAI and caregiver/insurance subreddits. Also usable in Claude Code and Cursor for prosumers.
- **Days to build:** 3
- **Risks:** HIPAA-adjacent content: act as a consumer-directed conduit, delete files within 24h, no retention. Telnyx account verification may take 1–2 days, so start today. Junk-fax law (TCPA) applies to unsolicited ads, so ban marketing content and cap at 5/day per user. Getting a PDF into the tool from Claude chat needs an upload link, which adds friction.
- **Investor judge's objection:** The category is saturated. Fax.Plus is already in Claude's connector directory (https://claude.com/connectors/fax-plus), and Faxette, Faxer, PromptFax ($2–4.50), Faxify, Faxend and PayPerFax all exist (https://mcpservers.org/servers/www-faxette-com-mcp). Faxette charges $5 for up to 100 pages, so a $9.99 5-pack has no edge, and the PDF-upload friction remains.
- **Engineer judge's objection:** The market is already saturated. Fax.Plus is in Claude's official connector directory (https://claude.com/connectors/fax-plus), and about 8 more fax MCPs exist (FaxDash, Faxend, Faxify with a free tier, Faxer, PayPerFax, Faxette). That leaves zero differentiation. PHI is sent without a BAA, and uploading the file from chat adds friction.

## 3. CallAhead (AI calls a business for you)

An AI voice agent calls a business number to check stock, hours, wait time or appointment availability, or to ask a simple question. It returns the transcript and a structured answer.

- **You'd say:** Call the three Walgreens near 94110 and ask if they have the Ozempic 1mg pen in stock today. Tell me which ones do.
- **Why the AI can't do it alone:** Placing an outbound phone call and holding a live voice conversation is a real-world side effect. Research found no hosted consumer 'call for me' connector, only DIY servers that need your own Twilio and ngrok setup (https://mcpservers.org/servers/popcornspace/voice-call-mcp-server).
- **Price:** $2.99 per call (up to 7 min), or a 5-call pack for $11.99.
- **Costs and margin:** A 5-minute call costs about $0.50–0.75, plus a Places or Lookup charge of about $0.02 and a share of the number cost. A pack nets about $8.5–9.5 on $11.99, roughly 75–80%.
- **Built on:** Vapi or Retell (about $0.07–0.15/min all-in, https://betonai.net/vapi-vs-retell-vs-bland-ai-voice-agent-pricing-2026/). A Twilio number. Google Places API for business numbers and to confirm the target is a listed business. Twilio Lookup for line type, rejecting mobile and residential numbers. Stripe credits.
- **How people find it:** Claude connector with demo videos (stock checks, 'is the DMV line long', 'does this vet take walk-ins'). Post in r/ClaudeAI, X and TikTok. The 'wow' factor drives shares.
- **Days to build:** 5
- **Risks:** Legal: the FCC treats AI voices as 'artificial voice' under the TCPA (https://www.fcc.gov/document/fcc-makes-ai-generated-voices-robocalls-illegal). Only call numbers that are Places-listed business landlines, open every call with an AI disclosure, never call consumers, and don't record in all-party-consent states, keeping transcripts only. Businesses hang up or route to IVR, so refund failed calls. Quality takes the most of the 5 days to get right. Strongest wow factor of the eight, and also the highest legal and operational risk.
- **Investor judge's objection:** There is a TCPA artificial-voice risk, plus a 5-day voice-quality grind with IVR and hang-up failure modes. The example prompt (calling pharmacies about Ozempic stock) is where pharmacists won't answer. Many consumer AI-caller apps already exist (OpenCall, Phoney, ChatPhone: https://apps.apple.com/app/id6760481743). Demand is mostly wow-factor, not repeat use.
- **Engineer judge's objection:** KaiCalls already ships this exact errand-call connector (https://mcpservers.org/servers/cgallic/kaicalls-mcp), and AgentCalls and Call2Me exist too. The FCC treats AI voices as artificial voice under the TCPA. Call quality, IVR handling and recording consent can't be made reliable in 5 days, and pharmacies largely won't answer stock questions for controlled drugs like Ozempic by phone.

## 4. Dear Future Me (scheduled physical letters)

Claude helps you write a New Year resolution letter, a letter to your kid on their 18th birthday, or a 'check on your goals' note. The service stores it and mails it as a real letter on a future date you choose.

- **You'd say:** Help me write a letter to myself about my 2027 goals and mail it to me on July 1 so I can check in halfway.
- **Why the AI can't do it alone:** It needs persistent state across months plus a scheduled physical side effect. ChatGPT Tasks are capped and recurring tasks stop after 2 runs (https://community.openai.com/t/recurring-task-limitations-are-counterintuitive/1391695.md), and neither assistant can mail anything.
- **Price:** $4.99 per future letter, or 3 for $11.99 (now, mid-year, year-end).
- **Costs and margin:** Lob B&W letter is about $1.06 (PostGrid) to about $1.20 on Lob PAYG, plus Stripe about $0.65. Net is about $3.0–3.3 per letter (65%). Cash is collected upfront and delivery is deferred, which is a deferred-revenue liability.
- **Built on:** Lob letters or postcards. Cloudflare Cron Triggers plus D1 for the schedule. Lob address verification. Email reminder before sending via Resend. Stripe Checkout.
- **How people find it:** Strong New Year seasonality: launch Dec 23–Jan 2 in r/getdisciplined, r/ClaudeAI and X. Physical goods, so eligible for ChatGPT external checkout in the long run. Gift angle: 'letter to your future kid'.
- **Days to build:** 3
- **Risks:** You must still be operating when letters come due, up to 12+ months out. Cap scheduling at 18 months and keep a reserve. Address changes: email a reminder 2 weeks before sending. Low ticket price. 'futureme.org' sends free emails, so the hook has to be the physical letter.
- **Investor judge's objection:** It's a $5 novelty with deferred fulfillment: you owe a mailing 6–18 months out for about $3 net. FutureMe already owns the habit for free, and generic letter MCPs (Mailsnail etc.) can already send a letter. No repeat purchase.
- **Engineer judge's objection:** A $5 ticket with delivery 6–18 months out leaves the founder owing mail for over a year for pocket change. FutureMe is free and anchors the price at zero, so expect tiny revenue.

## 5. ThankYou Run (post-holiday thank-you card batch)

Paste or dictate your gift list. Claude writes a personal note for each person, and ThankYou Run prints and mails the whole batch of cards, keeping an address book for next year.

- **You'd say:** Here are the gifts we got: Aunt Rose – scarf, the Kims – board game, Grandpa – $50. Write short personal thank-you cards from me and the kids and mail them all. Use the addresses from last year.
- **Why the AI can't do it alone:** It mails many physical cards at once and keeps an address book across sessions and across Claude and ChatGPT. The LLM can only draft the text. Existing mail MCPs send single postcards and have no batch or address-book flow.
- **Price:** $2.49 per card, minimum 5 cards. A 10-card pack is $22.
- **Costs and margin:** About $0.90 per card in cost. A 10-pack is $22 minus about $9 Lob minus $0.94 Stripe, which nets about $12 (55%). Average order of about 8–12 cards.
- **Built on:** Lob postcards at about $0.87–0.91 PAYG (https://lob.com/pricing, https://pricingsaas.com/companies/lob/diffs/2026W50). Lob bulk address verification. A small set of fixed card designs (no AI image generation, per Claude directory policy). D1 address book. Stripe.
- **How people find it:** Launch window Dec 26–Jan 15 (thank-you note season), plus weddings, baby showers and birthdays year-round. Parenting subreddits, Claude connector, X demo. Physical goods, so eligible for ChatGPT.
- **Days to build:** 4
- **Risks:** A crowded category: Postals, Posthaste, thanks.io and Send Postcard all exist (https://mcpservers.org/servers/thanks-io-agents). The differentiation is batch sending plus the address book, which is thin, and competitors can copy it. Address errors lead to reprint requests. Mail arrives in 3–7 days, which is fine for thank-you cards.
- **Investor judge's objection:** thanks.io, Postals and Send Postcard are already MCP-accessible, and the batch-plus-address-book differentiation is trivially copied. The cold start is that users must type 10 addresses into chat, which is the actual pain. Mail sent by Dec 26–Jan 5 arrives late and feels impersonal for a thank-you.
- **Engineer judge's objection:** thanks.io, Postals, Posthaste and PostGrid MCPs already send cards from chat. Batch sending plus an address book is a weekend feature for them. Address entry for 10 people inside chat is painful, and the thank-you window is about 3 weeks.

## 6. Inkwell Civic (real letters to your representatives)

Give your address and an issue. It finds your actual federal and state legislators, Claude drafts the letter in your words, and it is printed and mailed on paper with your real return address to each office.

- **You'd say:** I'm in Austin, 78704. Write a letter opposing the new data-center water permit and mail it to my state senator, state rep and both US senators.
- **Why the AI can't do it alone:** It needs an authoritative district lookup from the geocoded address and physically mails signed letters. Staff weight paper mail more heavily than form emails. The LLM can't reliably map an address to a district and can't send mail.
- **Price:** $3.49 per letter, or 'all my reps' (about 4 letters) for $11.99.
- **Costs and margin:** About $1.06–1.20 Lob plus about $0.01 geocode per letter. A 4-letter bundle costs about $4.80 + $0.65 Stripe, which nets about $6.50 (55%).
- **Built on:** Geocodio with congressional and state-legislative district fields (verify free-tier limits). The public unitedstates/congress-legislators dataset and the Open States API for state legislators. Lob letters. Stripe.
- **How people find it:** Activist and issue subreddits, local politics Discords, X. Spikes come with news cycles, starting with the January 2027 state legislative sessions. Nonpartisan positioning. Claude connector.
- **Days to build:** 4
- **Risks:** Political-content moderation: no threats, and the sender must be a real constituent with a verified address. Demand is spiky and news-driven. Low ticket price. Congressional mail goes through security screening and is delayed weeks, so set that expectation. Competitors like Resistbot exist for free (fax and email), so the paper letter has to be the premium.
- **Investor judge's objection:** Resistbot and congressional webforms are free. Congressional paper mail is irradiated and delayed weeks, so the paper premium is mostly illusory. Activists won't pay $3.49 a letter, and political-content moderation is a headache for one person.
- **Engineer judge's objection:** Resistbot is free and already mails, faxes and emails. Paper mail to Congress is held for weeks of screening, which kills the paper-letter premium. Political-content moderation and astroturf abuse risk stay high.

## 7. ChatBook (turn a conversation into a printed book)

Turn something you built with Claude into a real printed paperback or hardcover shipped to your door: a family recipe collection, grandpa's life story interview, a year-in-review journal, or bedtime stories you wrote with your kid.

- **You'd say:** Take all the family recipes we've collected in this chat, organize them into chapters, and print me 3 paperback copies to send to my mom and sisters.
- **Why the AI can't do it alone:** Print-on-demand manufacturing and shipping are physical. The LLM can lay out the text but can't produce a bound book. Typesetting a print-ready PDF to Lulu's spec, with bleed and spine width, is also done server-side.
- **Price:** $29 for a 6x9 paperback up to 150 pages, $45 hardcover, shipping included (US). Additional copies $15.
- **Costs and margin:** Paperback print is about $5–7, plus shipping about $5–6 and fee $1.75, for about $12–14 in cost. Stripe takes about $1.14. Net is about $14–16 per order (about 50%). The extra-copies upsell has higher margin. Verify Lulu's live pricing.
- **Built on:** Lulu Print API: print cost, shipping and about $1.75 fulfillment fee, billed per order (https://help.api.lulu.com/en/support/solutions/articles/64000254631). Server-side PDF generation from markdown (Typst or Paged.js run outside Workers, e.g. a small Fly.io box). Typography-only cover templates, no AI images. Stripe Checkout per order, which fits physical goods.
- **How people find it:** Gift and family angle on TikTok and Reddit (r/Cooking, r/genealogy, parenting). Physical goods, so it can eventually monetize inside ChatGPT via external checkout. Claude connector now.
- **Days to build:** 5
- **Risks:** PDF layout is the hard part: font embedding, spine width, cover dimensions. Templates must be locked down. Production plus shipping takes 1–2 weeks, so nothing is a holiday gift. Copyright: users may paste others' content, which needs ToS and an attestation. Reprint and quality complaints. Lulu approval of the API account is unverified, so test with the sandbox on day 1.
- **Investor judge's objection:** Print-ready PDF typesetting (spine and cover dimensions), Lulu API onboarding and a non-Workers render box will not ship cleanly in 5 days. Lead time of 1–2 weeks misses gifting. Mixbook and Blurb-style incumbents own the use case, and one bad print means a refund.
- **Engineer judge's objection:** Print-ready PDF typesetting (spine width, bleed, fonts) plus Lulu API onboarding won't be solid in 5 days, and a Lulu Print MCP already exists (https://glama.ai/mcp/servers/@devlimelabs/lulu-print-mcp). Arrival takes 1–2 weeks, so it misses the holidays. Quality complaints and reprints will consume the margin.

## 8. Grandma Gazette (monthly printed family newsletter)

Family members tell Claude what happened this month. Each month it compiles a printed, mailed 2–4 page newsletter to grandparents or relatives who aren't online.

- **You'd say:** Add to this month's Gazette: Maya lost her first tooth, we went to Tahoe, and Ben started basketball. Mail it to Grandma and Grandpa on the 1st like usual.
- **Why the AI can't do it alone:** It accumulates entries over a month across multiple contributors and sessions, then makes a recurring physical mailing on a schedule. The LLM has neither persistent shared state nor a printer or mailbox.
- **Price:** $7.99/month for 1 recipient, plus $3/month per additional recipient.
- **Costs and margin:** About $2 per mailed issue plus about $0.53 Stripe on $7.99, so about $5.4 net per month (68%). Recurring revenue is the point: 100 families is about $540/month MRR.
- **Built on:** Lob color letters (4 pages, about $1.5–2.2, check PostGrid color at $1.219/letter, https://www.postgrid.com/pricing-print-mail/). R2 for photos. HTML-to-PDF template. Cloudflare Cron. Stripe Billing subscription.
- **How people find it:** Parents and adult children of elderly parents: Facebook parenting groups, r/AgingParents, Claude connector demo. Shared family invite link so multiple contributors use their own Claude or ChatGPT. Physical goods, so eligible for ChatGPT external checkout.
- **Days to build:** 5
- **Risks:** Photos are the key feature, but getting images from a chat into an MCP tool needs an upload link, which adds friction. Subscription churn after the novelty wears off. Stripe's first payout is delayed. Freeprints, FamilyAlbum and Peecho-style products exist. Moderate support load: reprints, deceased-recipient sensitivity. MRR builds slowly, so little revenue by Dec 23.
- **Investor judge's objection:** Without photos it's worthless, and getting photos out of chat into the tool is clunky. FamilyAlbum and Famileo-style apps own this for grandparents. The multi-contributor flow means every family member needs their own AI connector, which won't happen. Zero revenue by launch.
- **Engineer judge's objection:** The core feature is photos, and photos can't flow cleanly from chat into an MCP tool. Multi-contributor invites, subscriptions and a monthly print template are too much for 5 days. The first issue mails in February, so there is $0 by launch, and FamilyAlbum and Freeprints-style incumbents exist.

# Live data, memory and timing

## 9. SlotSnipe: Global Entry and PreCheck interview finder

Tell Claude which enrollment centers and dates work for you. It watches the CBP scheduler every minute and emails or pushes you the moment a slot opens.

- **You'd say:** Find me a Global Entry interview at SFO or SJC before Feb 15, weekdays only. Ping me the second one opens.
- **Why the AI can't do it alone:** This needs continuous polling of fresh slot data and outbound alerts that fire while the chat is closed. ChatGPT Tasks are capped and recurring tasks stop after 2 runs (https://community.openai.com/t/recurring-task-limitations-are-counterintuitive/1391695). Slots open and vanish within minutes.
- **Price:** $19 per 30-day pass or $29 until booked. One free on-demand check_slots_now per day.
- **Costs and margin:** Infra costs about $0 on the Workers free/paid $5 tier, and email about $0.001 per alert. A $19 pass nets about $18.15 after Stripe. Comparables: Appointment Scanner $29/30 days, Global Entry Spotter $25 (https://www.nerdwallet.com/travel/learn/global-entry-spotter-review). 50 passes a month is roughly $900 MRR-equivalent.
- **Built on:** The CBP TTP public scheduler slot JSON (ttp.cbp.dhs.gov/schedulerapi/...; terms unverified, check before building) is polled every 60s by a Cloudflare Cron Worker. D1 stores watches. Alerts go by email via Resend and by push via ntfy.sh or Pushover, avoiding SMS 10DLC. The stack is Cloudflare Workers, workers-oauth-provider and Stripe Checkout.
- **How people find it:** r/GlobalEntry, r/TSA, r/awardtravel, r/ClaudeAI demo video. Pitch it to the January spring-travel booking crowd. Add to Claude by URL; also list on Smithery and the MCP registry.
- **Days to build:** 3
- **Risks:** CBP could rate-limit or block the endpoint, or its terms could forbid automated access (verify). Many free bots exist, so the edge is only the in-Claude convenience. Directory review may balk at government-site scraping. It can't be listed and charged for in ChatGPT because it's a digital service.
- **Investor judge's objection:** Free bots and ttptracker-style alerts already serve this, and paid Appointment Scanner and Global Entry Spotter exist. An undocumented CBP endpoint can be blocked at any time. Nobody needs it inside Claude: alert setup is a one-time form, so the 'agent-first' angle adds nothing.
- **Engineer judge's objection:** It depends on an undocumented DHS endpoint with unverified terms. CBP can block it at will, and 2026 DHS shutdowns already suspended Global Entry (https://www.bal.com/immigration-news/united-states-dhs-shutdown-update-global-entry-suspended/). Many free and cheap bots exist, directories may reject government scraping, and there is no ChatGPT monetization for a digital service.

## 10. CampWatch: Recreation.gov cancellation watcher

Claude sets up watches on sold-out campsites and permits (Yosemite, Glacier, Zion). You get an alert within minutes of a cancellation.

- **You'd say:** Watch Upper Pines in Yosemite for any 2-night stay Fridays in July, and North Pines as backup. Email me instantly.
- **Why the AI can't do it alone:** Availability changes minute to minute. Catching it needs persistent watches, high-frequency polling and outbound alerts. The LLM can only see a stale snapshot when asked.
- **Price:** $10/month or a $29 season pass (Jan–Sep), with 1 free watch for 7 days.
- **Costs and margin:** Polling is shared per campground, so cost grows with campgrounds, not users. Expect under $10/month infra at 1k watches. Margin is about 95%. Campnab-style competitors charge similar amounts (pricing unverified).
- **Built on:** The Recreation.gov RIDB API (free key; https://ridb.recreation.gov/docs) handles facility metadata. Recreation.gov's public availability JSON (the endpoint the site itself uses; check its terms) is polled by Cron Workers with jittered, cached per-campground fetches shared across users. Alerts go out via Resend and ntfy. Stripe handles billing.
- **How people find it:** Launch for the Jan–Mar summer booking window: r/camping, r/yosemite, r/NationalPark, r/overlanding, plus Claude connector posts. Seasonal recurring revenue, with reactivation every spring.
- **Days to build:** 4
- **Risks:** Recreation.gov's terms on automated polling, with IP blocks possible, so keep the rate low and the cache shared. Established competitors. The user still books manually (we don't auto-book, which avoids bot/ToS issues). Revenue is seasonal.
- **Investor judge's objection:** Recreation.gov now has native free availability alerts, and RIDB has no availability data, so you have to scrape the private endpoint. Outdoorithm offers free alerts plus a dev API, and Campnab is entrenched (https://outdoorithm.com/campground-alerts, https://recreation.gov/use-our-data). Free beats $10 a month.
- **Engineer judge's objection:** Availability isn't in the official RIDB API, only in undocumented endpoints. A Senate committee document flags a bot policy for Recreation.gov (https://www.energy.senate.gov/services/files/7B3D2747-0785-4F81-9B16-B2657076AD2C). Entrenched Campnab, Campflare and Apify scrapers exist, and an IP block kills the product overnight.

## 11. ReturnClock: holiday return and free-trial deadline keeper

Forward your order emails or list your gifts and trials in chat. It stores each item's real return window or trial end date from a maintained retailer policy table and emails you before money is lost.

- **You'd say:** I got AirPods from Apple, a sweater from Macy's, and started Peacock and Apple TV+ trials on Dec 25. Track all the deadlines and warn me 3 days before.
- **Why the AI can't do it alone:** It holds persistent per-user state across chats and devices and sends reminders that fire unprompted. It also uses a curated, kept-current table of 2026 holiday return policies (Apple Jan 8, Walmart/Macy's Jan 31, Best Buy restocking fees: https://www.digitalcitizen.life/holiday-return-deadlines-2026-walmart-target-apple-best-buy-macys/). LLM memory is unreliable and can't alert.
- **Price:** Free for 3 items. $4/month or $24/year for unlimited items plus all year-round subscription/trial tracking, which is the retention hook after January.
- **Costs and margin:** Near-zero COGS. Research flags weak WTP for return reminders alone (calendar reminders compete), so the bet is converting holiday users into year-round trial and subscription watchers. 1–3% paid conversion is realistic.
- **Built on:** D1 for state. Cloudflare Email Routing gives each user an inbound address for forwarded receipts. Resend sends reminder emails. A hand-curated JSON of the top 60 retailers' and top 30 subscriptions' policies is the proprietary asset. Stripe handles billing.
- **How people find it:** Launch Dec 23–26, which is perfect timing: post-Christmas posts on r/Frugal, r/personalfinance, r/ClaudeAI, plus X demos ('Claude saved me $240 on returns'). Ship the policy table as a free public page for SEO.
- **Days to build:** 3
- **Risks:** Low WTP and a crowded subscription-tracker category (Rocket Money and others). Policy table maintenance burden. Email parsing errors. Seasonal spike with heavy churn.
- **Investor judge's objection:** It's a reminder app. A calendar event from Claude does this for free, and Rocket Money owns subscription tracking. WTP for a $4/month return reminder is near zero, and the seasonal spike dies by Feb 1.
- **Engineer judge's objection:** A calendar reminder does this for free, and the LLM can look up return policies itself. Willingness to pay is near zero, Rocket Money owns subscription tracking, and the window closes about Jan 31.

## 12. Recall Radar: safety-recall watcher for your stuff

Claude logs your car VINs, car seats, kids' gear, appliances and new gadgets. The server checks NHTSA, CPSC and FDA recall feeds daily and emails you the moment something you own is recalled.

- **You'd say:** We got a Graco car seat, a Ninja air fryer and a 2021 RAV4 (VIN ...). Watch them all for recalls.
- **Why the AI can't do it alone:** It needs a persistent inventory plus daily diffing against fresh government recall feeds and proactive alerts. A one-off web search can't catch a recall issued next month.
- **Price:** $2.99/month or $19/year per household. Free tier: 1 vehicle.
- **Costs and margin:** Data is free and compute is trivial, so margin is about 97%. Low ticket, so it needs volume; 300 yearly subs is about $5.7k/yr. Parents of babies (car seats, cribs) are the highest-WTP segment.
- **Built on:** NHTSA recalls API by VIN and make/model (free; https://www.nhtsa.gov/nhtsa-datasets-and-apis), CPSC Recalls API (free; https://www.cpsc.gov/Recalls/CPSC-Recalls-Application-Program-Interface-API-Information) and openFDA food/drug/device enforcement (free). A daily Cron Worker does fuzzy brand/model matching with an LLM-assisted match-confidence step. Resend for email, Stripe for billing.
- **How people find it:** New-parent and post-holiday 'register your gifts' angle: r/BabyBumps, r/beyondthebump, r/cars, parenting newsletters. Durable recurring revenue with very low churn once set up.
- **Days to build:** 4
- **Risks:** Model-matching false positives and negatives (be clear it's 'possible match, verify'). Free NHTSA/CPSC email alerts exist, but they're per-product and clunky. Low price point. Liability framing: no safety guarantees.
- **Investor judge's objection:** NHTSA and manufacturers already send free recall notices, and car-seat registration cards do the same. Fuzzy matching of brand and model against CPSC text will produce false alarms or misses with safety-liability optics. Households won't pay $3 a month for a rare event.
- **Engineer judge's objection:** NHTSA and CPSC alerts are free, and automakers notify owners by VIN by law. Fuzzy model matching yields false negatives, which creates liability optics on safety items. A $19/yr ticket needs volume a solo founder can't get in a week.

## 13. Tax Shoebox: year-round tax document and deduction ledger

A persistent tax ledger Claude writes to all year. It logs deductible expenses, mileage and charitable gifts, tracks which W-2s and 1099s have arrived, alerts on IRS deadlines, and exports a clean CSV packet for your preparer or TurboTax.

- **You'd say:** Log $120 donation to the food bank today, 34 miles to a client meeting, and tell me which of my 1099s I'm still waiting on.
- **Why the AI can't do it alone:** It provides durable, structured, exportable state across months and across assistants (chat memory isn't a ledger). It also sends proactive deadline and missing-form alerts (Jan 31 W-2/1099 deadline, Apr 15, quarterly estimates), keeps the current-year IRS mileage rate, and generates file exports.
- **Price:** $5/month or $39/year. Free through Jan 31 to hook New Year starters.
- **Costs and margin:** Near-zero COGS and about 95% margin. Gig workers and freelancers (1099 filers) have real WTP; mileage apps like MileIQ charge about $6/month (verify). Annual plans sold in Jan–Apr lock in revenue for the year.
- **Built on:** D1/Postgres for the ledger, R2 for receipt images and exports, Resend for deadline and missing-form emails, plus a static IRS rate and deadline table updated yearly. Stripe handles billing.
- **How people find it:** New Year 'get your taxes together' push plus the Jan–Apr tax season: r/tax, r/freelance, r/doordash_drivers, r/uberdrivers, r/ClaudeAI. Content on 'Claude as your bookkeeper'.
- **Days to build:** 4
- **Risks:** Must avoid tax advice (it's a log and export tool only; categories are user-chosen). Sensitive financial data needs encryption and a privacy policy. Competes with QuickBooks Self-Employed and Everlance. Retention depends on the habit.
- **Investor judge's objection:** A ledger is just a database. A spreadsheet, Notion or Google Sheets connector does it for free, and gig workers already use MileIQ, Everlance or QuickBooks with auto GPS mileage, which chat logging can't match. It stores sensitive financial data and has habit-dependent retention.
- **Engineer judge's objection:** This is mostly a CRUD ledger. Claude plus a Google Sheet or Notion connector does it for free. Everlance, QuickBooks Self-Employed and MileIQ own the space, and sensitive financial data needs a privacy and security posture you can't build in 6 days. Free through Jan 31 also means $0 at launch.

## 14. Resolution Ledger: accountability that actually checks in

Claude sets up your 2027 resolutions as tracked commitments. The server emails or pushes a daily check-in, you reply with one tap or tell Claude, and it keeps the streak, history and weekly report that any assistant can read.

- **You'd say:** My resolutions: gym 3x a week, no alcohol weekdays, read 20 pages a day. Check in with me every evening at 9 and send me a Sunday report.
- **Why the AI can't do it alone:** It provides outbound, proactive check-ins and durable, tamper-evident streak state. OpenAI users keep asking for ChatGPT to message them first (https://community.openai.com/t/feature-request-allow-chatgpt-to-message-users-first/1395386), and Tasks are capped and unreliable for recurrence.
- **Price:** $6/month or $39/year. 14-day free trial starting Jan 1.
- **Costs and margin:** Costs are about $0.03/user/month in email, so margin is about 97%. Comparables: Vesper $15.99/month, CoachCall $9.99/month (https://apps.apple.com/us/app/vesper-ai/id6444138264). Expect high Feb churn, so push the annual plan at signup.
- **Built on:** Cron Workers schedule check-ins. Resend sends email check-ins with one-click 'done/missed' signed links, ntfy/Pushover handle push, and D1 stores state. Skip SMS (10DLC delays) and skip money stakes (the Claude directory rejects money-transfer tools: https://claude.com/docs/connectors/building/review-criteria).
- **How people find it:** The best seasonal hook of all, a Dec 26–Jan 5 launch: r/getdisciplined, r/decidingtobebetter, r/ClaudeAI, X threads 'I made Claude hold me accountable'.
- **Days to build:** 3
- **Risks:** Crowded category and brutal post-January churn. Without stakes, the differentiation is only 'lives in Claude'. Email deliverability for daily sends. Weak moat.
- **Investor judge's objection:** Habit apps are a graveyard: Streaks, Habitica and dozens of AI coaches. ChatGPT and Claude are adding scheduled or proactive messaging, which kills the one claimed moat. Churn hits 90% by February.
- **Engineer judge's objection:** Native scheduled tasks plus free habit apps cover this. Without stakes there is no reason to pay, and February churn erases January signups. It has the weakest moat on the list.

## 15. DelayClaim: flight disruption refund and compensation checker

Give Claude your flight number and date. It pulls the actual flight history (delay minutes, cancellation, cause where available), works out your DOT automatic-refund and EU261 eligibility, and keeps tracking your claim deadlines and airline responses.

- **You'd say:** My UA 1432 on Dec 22 was cancelled and I got rebooked 9 hours later. Am I owed a refund or compensation, and how much?
- **Why the AI can't do it alone:** It needs verified historical flight status data (actual departure and arrival times, cancellations), which the LLM can't fetch reliably and tends to hallucinate. It also stores persistent claim state with deadline follow-ups.
- **Price:** First lookup free. $4.99 per verified flight report, or $29/year unlimited for frequent flyers.
- **Costs and margin:** AeroAPI history costs cents to under $0.10 per query, so a $4.99 report has about 90% margin. The value anchor: AirHelp takes 35% of payouts (https://airhelp.com/en/price-list/), and EU261 pays €250–600.
- **Built on:** FlightAware AeroAPI historical flights (paid per query; https://www.flightaware.com/commercial/aeroapi/; verify history depth and pricing) with OpenSky as a fallback. The rules engine is hand-coded. D1 and Resend handle reminders. Stripe handles credits.
- **How people find it:** Holiday travel disruption timing (Dec 20–Jan 5 storms): r/travel, r/awardtravel, r/delta, r/unitedairlines, and X posts during weather meltdowns.
- **Days to build:** 5
- **Risks:** Rules complexity (extraordinary circumstances, connecting itineraries). Not legal advice; we don't file claims or collect money. AeroAPI history limits and costs. Episodic usage, so the annual plan is the recurring lever.
- **Investor judge's objection:** DOT refunds are now automatic, and AirHelp and Flightright check eligibility for free and file the claim. Paying $4.99 for a report that doesn't collect the money is weak. EU261 rules (extraordinary circumstances, connections) are hard to get right in 5 days, and AeroAPI history pricing is unverified.
- **Engineer judge's objection:** DOT refunds for cancellations are already automatic, and AirHelp and similar services have free eligibility checkers. EU261 edge cases (extraordinary circumstances, connections) won't be right in 5 days. Users won't pay $4.99 for a verdict they get free elsewhere, and the rules output reads like legal advice.

## 16. TourDrop: concert on-sale and presale watcher

Claude learns the artists you love and the cities you'll travel to. The server watches Ticketmaster and other event listings and alerts you when a show is announced and when presales open, before tickets vanish.

- **You'd say:** Track Phoebe Bridgers, Fred again.., and Bon Iver within 100 miles of Chicago or Denver. Email me the day a show is announced and an hour before presale.
- **Why the AI can't do it alone:** It needs continuous monitoring of fresh event announcements and on-sale times, persistent watchlists, and time-precise outbound alerts. The LLM only sees what exists when asked, and announcements drop without warning.
- **Price:** Free for 3 artists. $3/month or $24/year unlimited.
- **Costs and margin:** Free APIs, so about 97% margin. Bandsintown and Songkick alerts are free competitors, so the edge is presale-time alerts plus Claude-native setup. Low-ticket, volume-dependent recurring revenue.
- **Built on:** Ticketmaster Discovery API v2 (free key, about 5k calls/day; https://developer.ticketmaster.com/products-and-docs/apis/discovery-api/v2/) for events and on-sale/presale dates, plus SeatGeek API as a second source. Cron Workers diff new events, and Resend and ntfy send alerts. Stripe handles billing.
- **How people find it:** Festival-lineup season (Jan–Feb announcements): r/concerts, artist fan subreddits, r/ClaudeAI. A 30-second demo of Claude setting it up from your Spotify top-artists screenshot.
- **Days to build:** 3
- **Risks:** Free incumbents (Bandsintown, Songkick) weaken WTP. Ticketmaster API terms on commercial redistribution and alert use (verify). Must never auto-buy tickets (BOTS Act and scalping optics).
- **Investor judge's objection:** Bandsintown, Songkick, Spotify and artist emails already provide free announcement and presale alerts with auto-import of the artists you follow. The Ticketmaster Discovery API terms likely bar a paid resale-like alert product. $3 a month against free means near-zero conversion.
- **Engineer judge's objection:** Bandsintown, Songkick and Ticketmaster's own artist alerts are free and already notify on announcements and presales. Ticketmaster Discovery API terms restrict commercial use. Willingness to pay is roughly zero.
