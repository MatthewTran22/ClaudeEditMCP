# Decision memo: what to build Dec 17–23, 2026

## 1. Top 5

| # | Name | One-liner | Score | Fatal flaw (judges) | Verdict |
|---|---|---|---|---|---|
| 1 | Dear Future Me (scheduled physical letters) | Claude writes a letter; the service stores it and mails real paper on a future date | 25.5 | $5 novelty, FutureMe is free, fulfillment owed months out | **PICK**, with grafts: higher price, packs, 12-month cap, our own scheduler, "send now" mode |
| 2 | ProofMail (certified mail) | Claude drafts a cancellation or deposit letter; it goes out USPS Certified with a return receipt | 25 | Mailsnail (~$8.83), Piloxa, Mailbox.bot, PostalForm already do this cheaper; abuse and legal-advice (UPL) exposure | Graft the preview → confirm → send flow only. Don't lead with it. |
| 3 | FaxDesk | Fax a PDF from chat | 24.5 | Fax.Plus is already in Claude's directory, plus about 8 fax MCPs | Reject (saturated) |
| 4 | SlotSnipe (Global Entry) | Watches CBP interview slots and alerts you | 24.5 | Undocumented DHS endpoint; free bots; the agent adds nothing | Reject |
| 5 | Resolution Ledger | Daily check-ins and streaks for resolutions | 24.5 | Habit-app graveyard; native tasks; ~90% February churn | Graft the New Year "goals check-in" framing only |

## 2. The pick: SealedPost

The name is a placeholder. Don't use "FutureMe" or "Dear Future Me": FutureMe is an existing brand, and an iOS app called "Dear Future Me" already exists (https://apps.apple.com/app/id6755471995).

**Pitch:** "Plug SealedPost into Claude. Tell it your 2027 goals. On July 1 a real printed letter from you shows up in your mailbox." Use it for New Year check-ins, a letter to your kid on their birthday, or an anniversary letter to your partner.

**Why an LLM can't do this alone:**
- It needs state that persists for months, plus a scheduled physical side effect.
- ChatGPT recurring Tasks stop after 2 runs (https://community.openai.com/t/recurring-task-limitations-are-counterintuitive/1391695).
- FutureMe and its clones are email-only (https://www.pcworld.com/article/3072843/send-a-letter-to-your-future-self-with-futureme.html).
- The only physical-letter competitor I found is "Letter to Yourself", an old Product Hunt launch with unknown status (https://www.producthunt.com/posts/letter-to-yourself).
- Generic mail MCPs can't easily schedule months ahead. Lob's `send_date` is **Enterprise-only and capped at 180 days** (https://help.lob.com:443/developer-docs/use-case-guides/override-cancellation-window, https://help.lob.com/print-and-mail/building-a-mail-strategy/choosing-a-delivery-strategy). Owning the scheduler is the small moat.

**Example prompts:**
- "Help me write a letter to myself about my 2027 goals using what we talked about, and mail it to me July 1."
- "Write a letter to my daughter Maya for her 10th birthday on Aug 14 and mail it to our house."
- "Set up my 3 check-in letters: July 1, Oct 1 and Dec 31. Each one should remind me of a different goal."
- "What letters do I have scheduled? Move the October one to Nov 1 and change my address. I'm moving."

### MCP tools

All tools have a title and an annotation. The tool descriptions contain no pricing or promotion. Checkout links appear only in tool results.

| Tool | Input | Output | Hint |
|---|---|---|---|
| `verify_address` | `{name, line1, line2?, city, state, zip}` | `{normalized, deliverable: bool, warnings[]}` (Lob US verification) | readOnly |
| `preview_letter` | `{recipient_address_id \| address, sender_address, send_date (≤12 months), body_markdown, style: "classic"\|"handwritten-font"\|"minimal", sealed_note?}` | `{preview_id, preview_pdf_url, page_count, price_usd}` | readOnly |
| `schedule_letter` | `{preview_id, confirm: true}` | `{letter_id, status:"pending_payment", checkout_url}`, or `{status:"scheduled"}` if a pack credit was used | destructive |
| `list_scheduled_letters` | `{}` | `[{letter_id, recipient_name, send_date, status, excerpt}]` | readOnly |
| `update_scheduled_letter` | `{letter_id, body_markdown?, send_date?, address?}` | `{letter_id, new_preview_pdf_url}`; locked 3 days before send | destructive |
| `cancel_scheduled_letter` | `{letter_id}` | `{refunded: "credit"\|"stripe", amount}`; allowed until 3 days before send | destructive |
| `send_letter_now` | `{preview_id, confirm: true}` | `{letter_id, checkout_url}`, then a Lob ID and expected delivery date | destructive |
| `get_account` | `{}` | `{email, pack_credits, next_letter_date, buy_url}` | readOnly |

**Backend:**
- **Runtime:** Cloudflare Workers (TypeScript, `agents` McpAgent, streamable HTTP) with `workers-oauth-provider` (https://developers.cloudflare.com/agents/model-context-protocol/guides/remote-mcp-server/).
- **Data:** D1 for users, addresses, letters and the ledger. R2 for preview PDFs.
- **Sending:** a daily Cron Trigger picks up letters due in the next 2 days and calls the **Lob Letters API**, a B&W first-class letter. Lob renders an HTML template itself, so no PDF toolchain is needed.
- **Fallback:** PostGrid, which has a `sendDate` field but no documented maximum horizon (https://guides.postgrid.com/api/resources/print_mail/subresources/letters/index.md).
- **Address checks:** Lob US Verification.
- **Email (Resend):** a confirmation with the PDF copy; a reminder 14 days before send with a "confirm or change address" link; and "it's in the mail" with tracking.
- **Payments:** Stripe Checkout per order, plus a webhook on `checkout.session.completed`.

**Pricing:**
- $6.99 for a single letter.
- **$14.99 for a 3-letter "2027 Check-in Pack"** (anchor offer).
- $19.99 for the "Year of Letters" pack of 5.
- `send_letter_now`: $5.99.

**Unit economics.** Lob's Developer (pay-as-you-go) per-piece rate is about $0.83–0.91, still to be verified live (https://pricingsaas.com/companies/lob/diffs/2026W50, https://help.lob.com/print-and-mail/ready-to-get-started/pricing-details). Budget **$1.25** per letter all-in, plus about $0.02 for verification.

| Order | Price | Mail cost | Stripe fee | Net | Margin |
|---|---|---|---|---|---|
| 3-pack | $14.99 | $3.75 | $0.73 | ~$10.50 | 70% |
| Single | $6.99 | $1.25 | $0.50 | ~$5.24 | 75% |

- Cash arrives upfront, and Lob is charged only when the letter is sent. That is good for cash flow, and it is also the liability.

**Fastest path to the first dollar:**
1. Claude custom connector by URL. It works on Free (1 slot), Pro and Max (https://support.claude.com/en/articles/11175166).
2. A landing page with "Add to Claude" steps and a 30-second demo video.
3. Post Dec 23–Jan 2 on r/ClaudeAI, r/getdisciplined, r/decidingtobebetter, parenting subreddits, X and Show HN.
4. Submit to the Claude directory on Dec 21. Community listing comes after an automated scan (https://claude.com/docs/connectors/building/submission).
5. Submit a ChatGPT plugin in parallel as a lottery ticket. A mailed letter is a physical good, the only thing ChatGPT lets you monetize, via external checkout (https://developers.openai.com/apps-sdk/app-submission-guidelines). Expect review to take weeks.
6. Skip x402 and MPP.
7. Stripe's first payout lands about 7–14 days after the first charge, so early January.

**How the fatal flaws are mitigated:**
- **"$5 novelty, low ticket":** price at $6.99 and lead with the $14.99 3-pack. Gift and kid-birthday uses repeat yearly.
- **"FutureMe is free":** don't compete with email. The product is paper plus Claude writing from your real context. An email can't be put on a fridge or in a kid's box.
- **"Owe fulfillment 18 months out":**
  - Cap the horizon at 12 months at launch.
  - Hold a mail-cost reserve of $1.50 per letter in a separate account; at 1,000 letters that's $1,500.
  - The ToS promises a pro-rata refund and a PDF copy by email if the service ever winds down.
  - Every letter's PDF is emailed at scheduling, so the user is never left with nothing.
  - Schedules live in D1 with no cron state on any vendor, so switching between Lob and PostGrid is a one-file change.
- **"Generic letter MCPs can already send a letter":** they send *now*. The scheduler, reminders, address updates and the check-in-pack flow are the product.
- **Abuse risk:**
  - Lower than certified mail. The default recipient is the user's own verified address.
  - Letters to other people: at most 5 recipients per account, and a real sender return address is required.
  - Moderation: the OpenAI moderation endpoint or a keyword filter, plus a manual-review queue for non-self recipients during week 1.
- **Address changes:** a reminder email 14 days out and an update tool. A letter whose address fails verification at send time is held, and the user is emailed.

## 3. Day-by-day plan

**Dec 16 (today), evening:**
- Open Lob (Developer), Stripe, Cloudflare and Resend accounts with live keys.
- Run the riskiest-assumption spike (section 4).

**Dec 17:**
- Scaffold the Worker MCP with OAuth (email magic link via Resend) and the D1 schema.
- Build `verify_address` and `preview_letter`: an HTML template rendered to a Lob test-mode letter, returning the preview PDF.

**Dec 18:**
- `schedule_letter` and `send_letter_now` with Stripe Checkout (`client_reference_id=letter_id`), the webhook, and pack credits.
- `list`, `update` and `cancel`, including Stripe refunds.

**Dec 19:**
- The cron sender with idempotency (`Idempotency-Key = letter_id`).
- Resend emails: confirmation with PDF, T-14 reminder, mailed.
- Moderation and rate limits.
- End-to-end test in Claude on Free and Pro accounts.

**Dec 20:**
- Landing page (Cloudflare Pages): Add-to-Claude steps, privacy policy, terms (wind-down refund clause), support email.
- 3 letter styles. Record the demo video.
- Send 2 real live letters to yourself: one now, one scheduled 2 days out.

**Dec 21:**
- Submit to the Claude directory (annotations, privacy policy, icon, Stripe domain as an allowed link URI).
- Publish to the MCP registry and Smithery. Start the ChatGPT plugin submission.

**Dec 22:**
- Soft launch to 10–20 friends and X with a "first 50: 3-pack $9.99" offer. Fix bugs.

**Dec 23:**
- Public launch on Reddit, Show HN and X with the "Claude will mail you your resolutions in July" demo.
- Goal: first paid order.

## 4. Prototype first today: the riskiest assumption

**Assumption:** a live Lob Developer account can send a letter from a Worker using an HTML body, without account review or approval. Also, Claude will surface a checkout URL from a tool result and the user can complete it, closing the loop.

The Lob plan question is real:
- Lob's own pages conflict on what the Developer plan includes. The current help center says certified mail is available on Developer, while an older pricing page shows it as unavailable (https://help.lob.com/print-and-mail/ready-to-get-started/pricing-details).
- Scheduling is Enterprise-only, which is why we own the cron.

**Spike (about 3 hours):**
1. A one-file Worker with a single tool `send_test_letter`. It calls `POST https://api.lob.com/v1/letters` with an HTML `file`, `color:false`, `use_type:"operational"` and your own address. Run it in test mode, then live mode once.
2. Add it as a custom connector in claude.ai (authless for the spike). Confirm Claude renders the returned Stripe Payment Link and the webhook flips the D1 row.
3. If Lob live mode is gated, switch to PostGrid the same day (B&W letter about $1.06, https://www.postgrid.com/pricing-print-mail/).

Also today: put up the landing page with a $14.99 Stripe Payment Link for "pre-order your 2027 check-in letters." That tests demand before the code exists.

**Stack:**
- **Language and server:** TypeScript; Cloudflare Workers with `agents` (McpAgent, streamable HTTP) and `@cloudflare/workers-oauth-provider`.
- **Storage and scheduling:** D1, R2, KV and Cron Triggers.
- **Libraries:** zod for schemas, `stripe` (fetch client).
- **Vendors:** Lob REST via fetch, Resend.
- **Hosting:** Cloudflare Pages for the landing page.
- **Cost:** about $5/month (Workers Paid), plus about $1.25 per letter, plus Stripe fees.
- **Testing:** MCP Inspector locally.

**Main open risks:**
- Lob live access on the Developer plan is unconfirmed.
- Demand at $6.99–14.99 is unproven.
- Directory listing time is unknown, so plan on direct URL distribution.