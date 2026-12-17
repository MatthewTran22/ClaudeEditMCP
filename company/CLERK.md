# Sign-in with Clerk, and the cheapest database (research, 17 December 2026)

Research only. Nothing was signed up for, installed, accepted or built. Every web page below was read on **17 December 2026**. "Not confirmed" means the docs I read did not say, and I did not guess.

## Verdict

**Yes, with caveats.** Clerk can be the sign-in server for our MCP address: its docs say it supports the things Claude asks for (PKCE, Client ID metadata documents, dynamic client registration, a consent screen, tokens bound to our address). Its tokens are signed JWTs that we can check in plain Rust with a public key, so no Clerk code library is needed. The caveats: (1) Clerk's own MCP guides cover only JavaScript (Next.js, Express, Hono), so the Rust side is ours to write, a small amount; (2) a live Clerk setup needs a **domain we own**, so we need a domain before launch; (3) one thing must be tested for real before we trust it: that Claude's sign-in works against Clerk (see "Unknown"); (4) do **not** use Clerk Billing for money, keep access dates in our own database and use Stripe directly.

On the database: a plain SQLite file **cannot** work on Vercel (nothing is kept). **Turso** (hosted SQLite, free plan) works and is cheap. On Vercel, **Hobby is for non-commercial use only**, so once people pay we need **Vercel Pro, about $20 a month**.

## What Clerk does / what we still build

| What Clerk does | What we still build (Rust) |
|---|---|
| Hosted sign-in and sign-up pages, and the consent page ("Claude wants access") | Nothing for those pages. We only link to them |
| Is the OAuth server: authorize, token, refresh, revoke, key list, discovery document | The "protected resource" document on our address that points to Clerk |
| Lets Claude register itself (DCR) or identify itself by a web address (CIMD) | Nothing, once those switches are on in the Clerk Dashboard |
| Issues signed tokens (JWT) bound to our MCP address | Check each token on every MCP request: signature, expiry, audience, issuer |
| Keeps the account (email, password, Google login) | A table of "who has access to which product until which date" |
| Signs the desktop app in (browser + loopback address + PKCE) | The app's sign-in code, and matching app and Claude by account id |
| Stores users | Allow? prompt in the app, connection list, one-click remove |
| Optional billing (Clerk Billing) | We do **not** use it. Stripe directly, later |

## 1. What Claude needs from a remote MCP server today

Sources: Claude's connector docs <https://claude.com/docs/connectors/building/authentication> and the MCP spec <https://modelcontextprotocol.io/specification/2025-11-25/basic/authorization> (also the draft at .../specification/draft/basic/authorization). Both read 17 Dec 2026.

- **401 first.** An unauthenticated MCP request must get HTTP 401 with `WWW-Authenticate: Bearer resource_metadata="https://.../.well-known/oauth-protected-resource"`. Claude ignores that header on a 200.
- **Protected resource metadata (RFC 9728)** is a must. Its `resource` must equal our MCP address exactly as the person types it into Claude. `authorization_servers` must list Clerk first: **Claude uses only the first entry**. The document can sit on any https address (useful on Vercel).
- **Authorization server metadata (RFC 8414 or OpenID discovery)**: served by the authorization server (Clerk). It must say `code_challenge_methods_supported` with S256, or Claude refuses. That host must be reachable from Anthropic's published address range.
- **PKCE with S256** on every request. Claude sends it always.
- **Client registration**: Claude uses either CIMD or DCR. Claude picks CIMD only if the server's metadata says both `client_id_metadata_document_supported: true` and `none` in `token_endpoint_auth_methods_supported`; otherwise it falls back to DCR. Claude also supports a client id and secret typed in by the person, and Anthropic-held credentials (needs the directory).
- **Callback addresses**: Claude on the web, Desktop, mobile: exactly `https://claude.ai/api/mcp/auth_callback` (the support article says it may later also be claude.com, so allow both: <https://support.claude.com/en/articles/11175166-using-remote-mcp-servers-with-claude-ai>, from the search result only, the page itself I did not open). Claude Code: loopback on any port, `http://localhost:PORT/callback` or `http://127.0.0.1:PORT/callback`.
- **Resource indicator (RFC 8707)**: the client must send `resource` (our MCP address) in the authorize and token requests, and **we must reject tokens whose audience is not us** (spec, "Token Audience Binding").
- **Tokens**: `Authorization: Bearer` on every request, never in the address. Expired or bad token gives 401. Claude refreshes on 401 and about 5 minutes before expiry. A dead refresh token must give `invalid_grant`. Refresh tokens must rotate for public clients.
- **Speed**: 10 seconds for discovery, registration and token endpoints; 30 seconds for refresh. The token endpoint must take form-encoded bodies.
- Not supported: machine-to-machine `client_credentials`.

## 2. Can Clerk be the authorization server?

Yes, on paper. Sources: <https://clerk.com/docs/guides/configure/auth-strategies/oauth/how-clerk-implements-oauth>, <https://clerk.com/docs/expressjs/guides/ai/mcp/build-mcp-server>, <https://clerk.com/docs/guides/configure/auth-strategies/oauth/verify-oauth-tokens>, <https://clerk.com/docs/guides/sessions/manual-jwt-verification> (all read 17 Dec 2026).

- **Client registration**: CIMD supported (Dashboard switch "Allow public clients to connect"); CIMD clients always use PKCE S256 and always see the consent screen. DCR supported behind a switch "Publish DCR support". Clerk warns DCR is a public, open registration endpoint and prefers CIMD.
- **PKCE**: "Require PKCE" is on by default for new instances; plain or missing PKCE is rejected.
- **Discovery**: `/.well-known/oauth-authorization-server` on Clerk's Frontend API address. Lists authorize, token, JWKS (key list). Also `/oauth/userinfo`, `/oauth/token_info` (introspection), `/oauth/token/revoke`.
- **Consent screen**: on by default, hosted by Clerk, always on when DCR is on.
- **Token format**: **JWT by default** (checked offline with the public key; a revoked JWT stays valid until it expires). Opaque is a per-app option and then needs a call to Clerk (`POST https://api.clerk.com/oauth_applications/access_tokens/verify`, needs our secret key).
- **Lifetimes**: access token 1 day, refresh token 10 years, authorization code 10 minutes. Refresh tokens rotate; reuse of an old one revokes the grant. Grace period 0 to 60 seconds (30 recommended).
- **Audience**: turn on "Include Audience" (OAuth applications, Settings). Then tokens carry `aud` only if the client sent our address as `resource`. Claude does send it.
- **Verifying a JWT by hand**: public key from `https://api.clerk.com/v1/jwks` or `<Frontend API>/.well-known/jwks.json`; check signature, `exp`, `nbf`; check header `typ` is `at+jwt` (so a session token is not accepted); check `aud`. The manual page does not need the secret key. (Whether the Backend API JWKS address needs a key: not stated. Use the Frontend one.)
- **Clerk's MCP tooling**: `@clerk/mcp-tools` (JavaScript), plus guides for **Next.js, Express and Hono** (<https://clerk.com/docs/guides/ai/mcp/build-mcp-server>). Dashboard has "Agents, MCP servers" where you register the full MCP address. The Express guide wants the Secret Key for its helper, but its manual route (`audience: resourceUrl`) is plain JWT checking. Nothing for Rust.
- **Scopes**: built in `openid profile email public_metadata private_metadata offline_access`; custom scopes can be added.

## 3. Rust

- **No official Clerk Rust SDK found.** `clerk-rs` (<https://github.com/DarrenBaldwin07/clerk-rs>, <https://docs.rs/crate/clerk-rs/latest>) is community made, by one person's account, 186 stars, 5 open issues, latest listed 0.4.2; its README says it is not tied to Clerk. It covers the Backend API and has axum middleware. I could not see commit dates. Another one, `clerk-fapi-rs`, is marked work in progress. **Risk: medium. We should not depend on either.**
- **What we need on the server**: (a) serve one JSON document (protected resource metadata); (b) answer 401 with the right header; (c) check a JWT with Clerk's public keys (cache the key list). All plain HTTP and JWT checking. A JWT crate exists for Rust (I did not check which today; choose one when building and read its page then).
- **Hosted by Clerk, not by us**: sign-in, sign-up, consent, the token endpoint, the key list, discovery. We never see passwords.
- **Claude's wrinkle**: Claude asks our address first, finds Clerk's address in our document, then talks to Clerk directly. Clerk's address must be reachable from Anthropic. Fine for a hosted service.

## 4. The desktop app signs in to the same account

- Clerk documents a **CLI-style pattern for native apps**: create an OAuth application with "public client" and "PKCE required", register redirect `http://127.0.0.1/callback` **without a port**; at run time the app opens the system browser, listens on `127.0.0.1` with a port the OS picks, and Clerk "accepts loopback callbacks with dynamic local ports" (<https://clerk.com/blog/adding-clerk-auth-to-your-cli>, read 17 Dec 2026). Endpoints: `/oauth/authorize`, `/oauth/token` (code plus verifier, and refresh).
- The app can ask for `resource` = the bridge's app address, so its token is for the bridge only.
- Clerk also has a **device code grant**, in **beta, you must ask support to turn it on**, and it uses no redirect and no PKCE (<https://clerk.com/docs/guides/configure/auth-strategies/oauth/device-authorization-grant>, from search). Not needed for a desktop app that can open a browser.
- Clerk has an Electron SDK in beta; we are Tauri/Rust, so not useful.
- **Matching**: the Clerk user id (`sub` in the token) is the same in Claude's token and the app's token. The bridge matches by `sub`.
- "Allow? for a new connection" stays: it is our rule in the app and the bridge, Clerk does not do it.
- Not confirmed: whether the OAuth application for the desktop app can be created on the free plan from the Dashboard only (the Dashboard path exists per the blog); I did not see a plan restriction.

## 5. Marketplace fit (several MCP servers, one account)

- One Clerk application = one account for every product. Each MCP server is registered in the Clerk Dashboard ("Agents, MCP servers") with its own full address; tokens carry that address as `aud`. A token for the video editor is refused by another server (that is exactly what the audience check is for).
- **Where "access to product X until date" lives: our own database, not Clerk user data.** Why: (a) the bridge checks the clock on every call and Clerk's data in a 1-day JWT can be stale; (b) payments from Stripe write there directly; (c) no lock-in: leaving Clerk later only means mapping user ids. The table is: account id, product, access until, plus payment id. (Clerk user metadata exists, `public_metadata`/`private_metadata` scopes, but it is a poor place for payments.)
- Organizations: not needed.
- **Clerk Billing** (<https://clerk.com/docs/guides/billing/overview>, <https://clerk.com/pricing>): Stripe is the card processor, but plans and subscriptions live in Clerk, not in Stripe ("a separate product from Stripe Billing"). Fee **0.7% on top of Stripe's 2.9% + $0.30**. USD only; **subscriptions only** (no one-time purchases mentioned); no tax or VAT; Clerk is not a merchant of record; no refunds from Clerk; no 3D Secure support, so those payments fail. That is a bad fit and a lock-in. **Skip it.**

## 6. Cost and limits

Source: <https://clerk.com/pricing> (page undated), <https://clerk.com/docs/guides/development/deployment/production>, read 17 Dec 2026.

- **Free (Hobby)**: 50,000 "monthly retained users" per app (a user counts if they return 24 hours or more after signing up), 3 dashboard seats, unlimited apps, 7-day sessions. **$0 for us for a long time.**
- **Pro**: $25 a month ($20 annual): MFA, custom session length, one SSO connection. Beyond 50,000 users: $0.02 per user a month. Satellite domains $10 a month.
- Not confirmed: whether the OAuth provider features (CIMD, DCR, consent) are on the free plan. The pricing page lists no restriction and the guides name no plan. **Check in the Dashboard when the founder creates the account.**
- **Production needs a domain we own and DNS records** (CNAMEs). The docs: "You will need to have a domain you own." They do not mention vercel.app. So: **a `*.vercel.app` address is fine for our MCP address** (Claude only needs https), but the live Clerk setup needs a domain, because it puts its own sign-in address (like `clerk.ourdomain.com`) on it. A **development** Clerk instance needs no domain (not read in detail; "Not confirmed" for whether Claude accepts a dev instance address, it should, being https). Pick the domain before launch; the marketplace needs one anyway.
- Dev keys are `pk_test_`/`sk_test_`; live keys `pk_live_`/`sk_live_`.

## 7. Alternatives, three lines each

I did **not** read their docs today; these lines are from general knowledge and only say Clerk is not the only way. Read before relying.

- **Our own OAuth in Rust**: most control, no vendor, but we carry security risk (codes, refresh rotation, consent, registration abuse). Weeks of work. Not worth it for a solo start.
- **WorkOS AuthKit / Auth0 / Stytch**: all market MCP-ready OAuth. Similar shape to Clerk. Switching cost is low if the token check is our own small module.
- **Supabase Auth / Cloudflare's OAuth library**: Supabase Auth is a database login (OAuth provider mode exists, not checked). Cloudflare's library needs Workers, not Vercel. Not a fit.

**Is Clerk sound? Yes**, if the token check sits in one small Rust module (issuer, key list address, audience in config) so another provider is a config change.

## 8. Steps to build it with Clerk

**The founder does (we never get secret keys in chat):**
1. Decide and buy a **domain** (needed for production; not needed to start).
2. Create the Clerk account himself, accept its terms himself, create one **application**, choose its name.
3. In the Clerk Dashboard: turn on "Allow public clients to connect" (CIMD), "Include Audience", set the refresh grace period to 30 seconds. Register the MCP address under "Agents, MCP servers" when we have one. DCR only if the test shows Claude needs it.
4. Give us the **Publishable Key** (`pk_test_...`) and the Clerk **Frontend API address**. These are public.
5. The **Secret Key** (`sk_...`) goes only into the Vercel project's environment variables (Project Settings, Environment Variables) typed by the founder, never in chat or files. We should not even need it: JWT checking uses the public key. Only creating the desktop app's OAuth application from a script needs it, and that can be done by hand in the Dashboard.
6. Create the Vercel account and a Vercel Pro team when people start paying (see Database part).

**We build, in this order:**
1. Token check module (Rust): reads a JWT, checks `typ at+jwt`, issuer, `exp`, `nbf`, `aud` equals our address; key list fetched and cached. Fully tested with a test key we make ourselves.
2. The 401 answer and the protected-resource document (`resource` equal to the MCP address, `authorization_servers` = Clerk first, `scopes_supported`).
3. Account table: account id, product, access until. The bridge asks "access now?" per call (already the rule).
4. App sign-in: system browser, `127.0.0.1` listener, PKCE, refresh, store the token in the OS keychain; the bridge matches by `sub`.
5. The connection list and "Allow?" (already planned).
6. A small web page: sign-in link, list of connections, remove.

**Testable locally with nothing online:** items 1, 2, 3, the app's loopback listener and PKCE against a fake OAuth server we write, the queue and Allow? logic.
**Not testable until a Clerk development instance exists:** Claude's real sign-in (the CIMD or DCR choice), the exact token claims (`aud`, `typ`, `sub`), consent screen, token refresh timing, the app's registration of `127.0.0.1/callback`, and whether the dev address passes Anthropic's reachability.

## Unknown, plainly

- Whether Clerk's discovery document advertises both CIMD values Claude needs (`client_id_metadata_document_supported` and `none` as token auth method). If not, Claude falls back to DCR and we must turn DCR on. **Test this first.**
- Whether OAuth provider features need a paid Clerk plan.
- Whether a Clerk production instance may run behind a shared address: docs say own domain, silent on shared ones.
- Which JWT crate to use (not looked up).
- The `clerk-rs` repo's last commit date.

---

# Database: cheapest thing that works for 10 people

## 1. Can a plain SQLite file work on Vercel? No.

Vercel's guide: "Vercel functions have a read-only filesystem with writable `/tmp` scratch space up to 500 MB." Files in `/tmp` "belong to a single function instance" and "don't persist after the instance stops" (<https://vercel.com/kb/guide/how-can-i-use-files-in-serverless-functions>, read 17 Dec 2026). Two requests can reach two instances. So data would vanish and be split. A SQLite **file** is fine for local tests only.

## 2. SQLite you can reach over the internet

- **Turso (libSQL)**: hosted SQLite. Free plan (<https://turso.tech/pricing>): 100 databases, 5 GB, **500 million rows read and 10 million rows written per month**; Developer plan $4.99 a month (billed yearly). It is in the **Vercel Marketplace** as a native integration (<https://vercel.com/marketplace?category=storage>); free plan terms there not shown. Row counting (<https://docs.turso.tech/help/usage-and-billing>): "rows read" counts **scanned** rows, so every query needs an index; rows written is any insert or update. Over the limit, queries fail with `BLOCKED`.
- **Rust client `libsql`** (<https://docs.rs/libsql/latest/libsql/>, version 0.10.0): feature `remote` is "only HTTP code for running queries against a remote database", `Builder::new_remote(url, token)`; with `default-features = false` it avoids compiling C code. `core` and `replication` (embedded replicas) need a local disk and C code: **not usable on Vercel**. **Not confirmed**: that the remote mode runs on Vercel's Rust runtime. It is plain HTTP so it should; we test it in the first hour.
- **Cloudflare D1** (<https://developers.cloudflare.com/d1/platform/pricing/>): free 5 million rows read and **100,000 rows written per day**, 5 GB. The page I read did not say whether it can be called from outside Workers. **Not confirmed. Skip.**

## 3. Not SQLite, for comparison

- **Neon Postgres** (<https://neon.com/pricing>, <https://neon.com/docs/connect/connection-pooling>): free 100 CU-hours a month per project, 1 GB; compute **suspends after 5 minutes idle and cannot be turned off** (a cold start on the next query). `LISTEN/NOTIFY` is **not supported on pooled connections**, and on Vercel we would use the pooled address. Constant polling keeps compute awake: at the smallest size (I did not confirm it is 0.25 CU) 120 to 1,200 awake hours would use 30 to 300 CU-hours: could exceed the free 100.
- **Supabase** (<https://supabase.com/pricing>): free 500 MB, 2 active projects, **paused after 1 week of inactivity**; Pro $25 a month. Pausing is bad for a service people expect to answer.
- **Upstash Redis** (<https://upstash.com/pricing/redis>, <https://upstash.com/docs/redis/features/restapi>): free 500,000 commands a month, 250 MB; $0.2 per 100,000 after. Over HTTP, **blocking pops (BLPOP, BRPOP) are not supported**; pub/sub SUBSCRIBE works as server-sent events. Polling it would use up the free commands fast (see 5).
- **Vercel's own storage** (<https://vercel.com/docs/storage>): Blob (files), Global Config (settings, 250 writes a month on Hobby), Runtime Cache (not durable). **No Vercel database of its own**: databases come from the Marketplace (Neon, Upstash, Supabase, Turso, others).

## 4. What the bridge needs, in numbers

Plain assumptions (mine, not measured): a Claude tool call writes a job, the app claims it, the app writes the result, the cleanup removes it. About **4 writes** and, while Claude waits, **2 to 60 reads** (one every 250 to 500 ms for 1 to 30 seconds), plus 2 reads for access and connection. The app's idle long-poll: the function checks the database about every 500 ms for up to 50 s, so **about 7,200 reads an hour per open app**, and one small write a minute to say "app is alive".

| Per month, 10 people | Number | Turso free limit | Used |
|---|---|---|---|
| Idle polling reads (4 h a day, 30 days, 500 ms) | 120 h x 7,200 x 10 = **8.6 million** | 500 million | 2% |
| Reads from Claude calls (100 calls a day each, 40 reads) | 3,000 x 40 x 10 = **1.2 million** | | 0.2% |
| Writes: calls (4 each) + alive pings | 3,000 x 4 x 10 + 72,000 = **about 190,000** | 10 million | 2% |
| Account and access reads | negligible | | |

Even at 100 times as many people the writes (19 million) would pass the 10 million free limit before the reads do, so **writes are the first limit**, not reads.

**"SQLite is bad at writes": honest answer.** SQLite lets **one writer at a time** but many readers (official: <https://www.sqlite.org/wal.html>: "there can only be one writer at a time"). On a local disk that still means thousands of small writes a second (third-party figures only, from 4,800 to 10,000 a second, not official). Our worry is different: **Turso is over the network, so each write waits a round trip**. Turso publishes no write speed numbers I could find; its site says "multiple writers, zero conflicts" for its new engine without detail. My own estimate, not a measurement: tens of writes a second for a remote database is safe to assume. Our need: 10 people is well under 1 write a second on average. 1,000 people, with 1 in 10 working at once and a call every ~10 s with 4 writes each, is about 40 writes a second at peak: **borderline, and unproven**. So: at 10 it is not a problem at all; at 1,000 we should measure, cut the alive pings, and be ready to move the queue part. (It would also exceed Turso's free write limit and need the $4.99 plan.)

## 5. Waiting without LISTEN/NOTIFY

- A waiting request on Vercel costs **memory time, not processor time**: "Provisioned Memory ... continues billing while handling requests, even during I/O" and "Active CPU ... pauses billing when your code is waiting" (<https://vercel.com/docs/functions/usage-and-pricing>). One instance can serve many requests at once ("optimized concurrency"), and memory is billed per instance while any request is in flight, not per request. **Hobby cannot change function memory** (it is 2 GB). Hobby includes 360 GB-hours, which is **180 instance-hours** at 2 GB.
- The app's 50 s long-poll is the expensive part: if one instance is always busy during app-open hours, 10 people x 4 h x 30 days = 1,200 app-hours. If all overlap into the same 4 hours: 120 instance-hours (240 GB-hours, under Hobby's 360). If spread out: up to 1,200 instance-hours (2,400 GB-hours). On Pro at $0.0106 per GB-hour (Washington DC region) 2,400 GB-hours is about $25, and Pro's $20 credit offsets part. **How many requests a Rust instance shares is not confirmed.**
- **Cheaper ways considered**:
  1. **Upstash blocking pop**: not supported over HTTP. Dead.
  2. **Upstash pub/sub over SSE** to wake a waiting request: works in principle, but adds a second service, and its commands count against 500,000 free a month; constant polling by 10 people would be 8.6 million. Not cheaper, more parts.
  3. **Short polls from the app** (no long hold): every 2 s means 8.6 million invocations a month for 10 people, over Hobby's 1 million; on Pro about $5 at $0.60 per million. Latency up to 2 s. And an idle app can slow to every 10 to 30 s, as VERCEL.md item 4 already says; that makes the first answer slow.
  4. **Hold the app's request, poll the database** (current design): cheapest in invocations (about 86,000 a month), costs memory time.
- **Recommendation**: keep the long hold and the database look every 250 ms for the first 3 s, then every 500 ms to 1 s, in **Turso**, with an index on (account, status). The Claude side does the same while it waits. Add the alive ping only once a minute. Switch an idle app to slower polls after a quiet while. This needs one small storage interface in Rust (a trait) so the polling can later be swapped for a push method.

## 6. Vercel Hobby (free) itself

- Limits (<https://vercel.com/docs/plans/hobby>, <https://vercel.com/docs/functions/usage-and-pricing>, <https://vercel.com/docs/functions/limitations>, <https://vercel.com/docs/limits>): 1,000,000 invocations, **4 hours Active CPU**, **360 GB-hours memory** a month; maximum duration 300 s; 2 GB / 1 vCPU, not changeable; request body 4.5 MB; 100 deployments a day. Going over: Vercel can **pause the whole team** for 30 days; a paused Hobby team "doesn't resume on its own".
- **Commercial use is not allowed on Hobby.** Terms of Service (<https://vercel.com/legal/terms>), section 4: "You shall only use the Services under a Hobby plan for your personal or non-commercial use." And: "We reserve the right to disable or remove any Project or website deployment on the Hobby plan with or without notice." The terms do not define "commercial". Selling access to a service is plainly commercial in everyday meaning. The Vercel pricing page I read does not repeat the rule, the terms do. Fair use guidelines: <https://vercel.com/docs/limits/fair-use-guidelines> (a list of usage "guidelines", not a commercial-use rule).
- **Cheapest allowed setup once anyone pays: Vercel Pro, $20 a month**, which includes $20 usage credit (<https://vercel.com/pricing>). Extra team seats are $20 per user a month (Hobby page). Free for building and testing by the founder alone. Not confirmed: whether a private test with friends who do not pay counts as commercial. Safest to be on Pro from the first paying person.

## 7. Recommendation

- **Setup**: Vercel (Hobby while only the founder tests, **Pro from the first sale**) + **Turso free plan via the Vercel Marketplace or direct** + Clerk free + a domain + Stripe later.
- **Monthly cost for 10 paying people**: about **$20** (Vercel Pro), perhaps $20 to $30 if memory time passes the credit (my estimate above). Turso $0, Clerk $0. A domain: price not checked, usually a few dollars a month at most. Stripe takes its fee per sale.
- **What the founder signs up for himself**: Vercel (and Pro when paying), Turso (or through Vercel Marketplace, which asks him to accept terms), Clerk, a domain registrar, later Stripe. He types secrets into Vercel's environment variable page, never in chat.
- **At 1,000 users without a rewrite**: Clerk stays free (50,000 limit). Turso moves to the $4.99 Developer plan (the free 10 million writes would be passed). The always-held app requests on Vercel get expensive as users grow (worst case 1,000 x 4 h x 30 = 120,000 app-hours; at 2 GB that could be thousands of dollars if nothing shares an instance, far less if requests share instances; not measured). Then the answer is **not** a rewrite: the same Rust code with the same storage trait moves to **a small always-on server** where the app's connection stays open for free, and the database can be Postgres or the same Turso. That is why we keep storage behind **one small Rust trait** (jobs, answers, accounts, connections, access) with two parts: a local SQLite file for tests (same SQL as Turso, since both are SQLite) and Turso for real. This changes VERCEL.md item 2 ("one Postgres with LISTEN/NOTIFY"): that is no longer the plan; Postgres stays only as the later option.
- **Needs a database for testing?** No hosted database is needed to test. The same trait runs on a local SQLite file for the connection records, access dates and the job queue. Only a "does `libsql` remote work on Vercel's Rust runtime" check needs a real Turso database.
