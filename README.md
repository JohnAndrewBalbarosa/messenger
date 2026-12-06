# Messenger Tasks — Rust CLI

## Architecture and headless contract

Modular monolith with application workflows and focused adapters; no framework rewrite.

| Module | Responsibility |
| --- | --- |
| `main.rs` | CLI wiring and terminal outcome |
| `application/` | Command orchestration; collection/import and inquiry workflows |
| `housing/` | Post identity, evidence fields, keyword/budget comparison, inquiry template |
| `workflow/` | Versioned SHA-256 identities and immutable inquiry intent |
| `storage/` | SQLite schema, atomic listing upserts, approval/action ledger, reply evidence |
| `browser/session.rs` | Dedicated profile, headless mode, cancellation and bounded cleanup |
| `browser/auth.rs` | Existing manual login and authentication/thread checks |
| Other `browser/` modules | Messenger discovery/history, Facebook posts, composer and outgoing evidence |
| `events.rs` | Existing bounded, content-free structured lifecycle events |

Normal operations are **headless-only**, including collection, history, sending and replies.
Only explicit `login` opens a visible dedicated browser. Expired authentication, encryption,
CAPTCHA or account dialogs stop the operation; no visible fallback or dismissal.
The existing ChromeDriver must be running locally; no attachment to personal Chrome.

### Housing workflow

Automated collection requires platform permission; group membership/login alone does not
establish that permission. No live collection or outreach is part of automated verification.
Use local evidence imports when collection is not authorized or the DOM is unsupported.
Facebook Marketplace, OCR, automatic contact discovery and arbitrary search pages are not supported.

```powershell
messenger-tasks housing import --input listings.json
messenger-tasks housing collect --source "https://www.facebook.com/groups/GROUP_ID" --max-posts 30 --acknowledge-platform-permission
messenger-tasks housing shortlist --location Eastwood --max-rent 10000
```

`listings.json` is a UTF-8 array (1–500 records; at most 2 MB):

```json
[{"source":"https://www.facebook.com/groups/111/posts/222","text":"Location: Eastwood\nMonthly rent: PHP 8,000\nAvailability: ask owner","posted_at":null}]
```

- Collection reads at most 100 posts, eight snapshots, and 16,000 characters per article;
  it may stop earlier on stalls. Identity needs a supported stable post permalink.
- Source URL/post identity ignores tracking parameters; content SHA-256 identifies versions.
  Relative dates and collection time are not part of content identity.
- Same post with changed rent updates one listing. Same-content reposts are flagged in the
  shortlist, not merged automatically; similar wording alone cannot identify a unit.
- Rent extraction accepts only explicit `Monthly rent:` or `Rent per month:` integer amounts;
  unsupported ranges, per-head qualifiers and ambiguous prices remain unknown.
- Location/availability fields are quoted evidence, not verified facts. Comparison uses
  a location keyword and optional budget; it does not claim proximity or commute duration.
- Shortlist returns latest 500 stored posts. No exhaustive coverage or landlord authenticity claim.

### Direct messages to allowlisted chats

```powershell
messenger-tasks allow add "https://www.facebook.com/messages/t/THREAD_ID"
messenger-tasks message send --account-id FACEBOOK_USER_ID --chat "https://www.facebook.com/messages/t/THREAD_ID" --text "Exact text"
messenger-tasks message send --account-id FACEBOOK_USER_ID --chat "https://www.facebook.com/messages/t/THREAD_ID" --text "Exact text" --confirm-send
```

- Without `--confirm-send` it only prints a preview (account, chat, exact text) and opens no browser.
- The chat must already be in the allowlist; `--text-file` (UTF-8, up to 4,000 bytes) is for multi-line text.
- With `--confirm-send` it uses the same headless composer path as inquiries: dedicated profile,
  account and thread verification, refusal when a matching outgoing message already exists,
  one insertion, one Send click, then a check for new outgoing evidence.
- Outcome: `sent` (outgoing evidence seen), `not_sent` (failed before the Send click, e.g.
  ChromeDriver down, login expired, unsupported composer), or `uncertain` (clicked or interrupted
  without confirmation). Uncertain attempts are never retried; review the thread yourself.
- Ledger `direct_messages` stores account, chat, payload SHA-256 and status, never the text.
  Limits: one active send per account, 20 `sent`/`uncertain` attempts per rolling 24 hours,
  30 seconds apart, and the same text to the same chat is refused for one hour.
- Still a headless Chrome session through the local ChromeDriver, not a private Messenger API.
  English Messenger UI labels are required for the composer and outgoing evidence.

### Approved inquiries and idempotency

```powershell
messenger-tasks inquiry prepare --account-id FACEBOOK_USER_ID --search-id eastwood-2026 --listing-id LISTING_ID --chat "https://www.facebook.com/messages/t/THREAD_ID"
messenger-tasks inquiry show --id INQUIRY_ID
messenger-tasks inquiry approve --id INQUIRY_ID --fingerprint EXACT_APPROVAL_FINGERPRINT --ttl 900
messenger-tasks inquiry send --id INQUIRY_ID --fingerprint EXACT_APPROVAL_FINGERPRINT --confirm-send
messenger-tasks inquiry replies --id INQUIRY_ID
messenger-tasks inquiry cancel --id INQUIRY_ID
```

- Prepare accepts optional `--message-file` (UTF-8, up to 4,000 bytes), `--destination`
  (default Eastwood), and `--purpose` (default initial). Verify exact recipient independently;
  the tool does not infer that a thread belongs to a listing author.
- `--account-id` is a numeric public Facebook user ID, **not** a password, cookie or token.
  Before composition/submission it must match the dedicated browser's authenticated account.
- Preview the exact draft, recipient and account before approval. Approval is payload-bound
  and expires after 60–3,600 seconds (default 900). Approval alone never sends.
- Intent identity is account + search ID + canonical thread + purpose. Message edits or
  reposts do not create another initial inquiry; conflicting payloads fail rather than replace.
- SQLite uniqueness and immediate transaction claims prevent duplicate local execution.
  Every attempted send counts toward a limit of five per account per rolling 24 hours,
  with at least 60 seconds between attempts. Limits are not platform authorization.
- State: `draft -> approved -> sending -> sent|uncertain`; draft/approved may be cancelled.
  A process crash leaves `sending`, recovered as `uncertain` on next locked workflow open.
- Composer inserts multiline text once, never types newline as Enter, refuses existing drafts,
  verifies the exact payload and recipient, and clicks one unique Send control at most once.
- `sent` means new matching outgoing UI evidence was observed, not recipient delivery/read.
  Missing or ambiguous confirmation, cancellation or cleanup failure produces `uncertain`.
  **Exactly-once remote delivery is not guaranteed** by browser automation.
- No automatic resend. After manually checking the thread, use
  `inquiry reconcile --id INQUIRY_ID --outcome sent --evidence-file review.txt` or
  `--outcome cancelled`; reconciliation cannot reset an inquiry for retry.
- Explicit follow-ups need a distinct purpose (for example `followup-1`) and fresh approval.
- Replies save bounded history evidence; sender roles, individual messages and extracted facts
  remain unverified. They do not automatically overwrite housing facts or trigger responses.
- No scheduler, autonomous batch outreach, bookings, payments, or automatic sensitive-data sharing.

### Workflow storage and dependencies

`%LOCALAPPDATA%\MessengerTasks\workflows.sqlite3` (plus WAL/SHM) contains private listing,
account/thread, draft and reply data. Do not commit, share, or ingest it into observability logs.
It uses Windows user-directory permissions, not promised custom ACLs or at-rest encryption.
Data stays local until the user removes it; no automatic retention/deletion policy is claimed.
Never delete the ledger to retry a send: it destroys duplicate protection. Back up DB/WAL
only after closing the CLI; preserve the browser profile separately without copying credentials.
Schema version 1 creates only new workflow tables; newer schemas fail closed.

Retained: Clap, Tokio, Fantoccini 0.22.1 and existing DOM extraction. Added:
- `rusqlite = 0.41.1`, bundled SQLite 3.54.0, MIT/public-domain licenses: closest fit for
  local transactions, uniqueness and durable claims; avoids a DB server or heavier async SQL stack.
  Its Rust 1.89 minimum raises this package's former 1.85 minimum; installed GNU 1.98 is compatible.
- `sha2 = 0.11.1`, MIT/Apache-2.0: maintained RustCrypto SHA-256 rather than custom hashing.
- Exact transitive versions are locked in `Cargo.lock`. No browser-framework migration.
  New integrations require the checks below; local checks are not an independent security audit.
  Shared `obs tech`/`obs reuse` commands are unavailable in the installed CLI; technology-memory
  status cannot be verified. Dependency selection/research is recorded here and in bounded events.

Sources: [rusqlite repository](https://github.com/rusqlite/rusqlite),
[rusqlite 0.41.1](https://docs.rs/rusqlite/0.41.1/),
[RustCrypto hashes](https://github.com/RustCrypto/hashes),
[SHA-2 package](https://docs.rs/sha2/0.11.1/),
[safe retries and request intent](https://aws.amazon.com/builders-library/making-retries-safe-with-idempotent-APIs/),
[Meta automated collection restrictions](https://about.fb.com/news/2021/04/how-we-combat-scraping/).

### Verification and recovery

After the complete change, run static checks, then the whole test pass:

```powershell
cargo +1.98.0-x86_64-pc-windows-gnu fmt --check
cargo +1.98.0-x86_64-pc-windows-gnu check --locked
cargo +1.98.0-x86_64-pc-windows-gnu clippy --locked --all-targets -- -D warnings
python -m py_compile tests/headless_smoke.py
cargo +1.98.0-x86_64-pc-windows-gnu test --locked
node tests/dom.js
node tests/workflows-dom.js
python tests/headless_smoke.py --driver "var/tools/chromedriver-155.0.8059.84/chromedriver-win64/chromedriver.exe"
```

The Python smoke uses real headless Chrome with a temporary synthetic profile and local HTML;
it does not visit Facebook or send real messages. Rust process tests exercise import through
approval/cancellation; storage tests cover duplicate claims, restart recovery and expiry.
Synthetic checks do not prove compatibility with the current live Facebook/Messenger UI.
Live sending requires a separately approved recipient/message; never use a real inquiry as a test.

Before this refactor, source files were backed up outside the workspace under
`%LOCALAPPDATA%\MessengerTasks\source-backups`. Restore source only with the CLI closed;
preserve the workflow ledger and reconcile any uncertain attempt before sending again.
No Git repository is initialized and no code is published by this change.

Local headless Messenger at housing workflows. Manual login lang ang visible; lahat ng normal browser operations ay dedicated-profile headless, walang active-Chrome attachment o visible fallback. May immutable inquiry drafts at explicit approved sending; walang external AI, autonomous outreach, reactions, deletes, background polling, o automatic task completion.

## Setup (Windows)

Kailangan: Rust 1.89+, Google Chrome, at compatible ChromeDriver sa PATH. Kunin ang driver mula sa official Chrome for Testing distribution; itugma sa installed Chrome version. Hindi awtomatikong nagda-download o nag-e-elevate ang CLI.

Sa kasalukuyang machine, wala ang MSVC `link.exe`. May installed Rust GNU toolchain at MSYS2 GCC; gamitin ang `cargo +1.98.0-x86_64-pc-windows-gnu` sa halip na `cargo` sa mga command sa ibaba. Walang global toolchain setting na binago.

Optional: kung portable Chrome (hal. Chrome for Testing) ang gamit at walang system Chrome, i-set ang
`MESSENGER_CHROME_BINARY` sa full path ng `chrome.exe`. Ginagamit ito ng CLI at ng `tests/headless_smoke.py`;
kapag hindi naka-set, walang nagbabago.

Sa hiwalay na terminal, patakbuhin ang trusted driver at panatilihing loopback-only:

```powershell
chromedriver --port=9515 --allowed-ips=127.0.0.1
```

Sa project terminal:

```powershell
cargo build --locked
cargo run --locked -- login
cargo run --locked -- allow add "https://www.facebook.com/messages/t/CHAT_ID"
cargo run --locked -- allow list
cargo run --locked -- scan
```

Palitan ang `CHAT_ID` ng actual ID mula sa conversation URL. Supported din ang `https://www.messenger.com/t/CHAT_ID`; kino-convert ito sa Facebook Messages URL. Walang scan kung empty ang allowlist. Hanggang 50 chats bawat scan.

Sa login window, ikaw ang mag-enter ng password, 2FA, at encryption PIN. Hindi ito hinihingi o nilolog ng CLI. Pagkakita ng authenticated cookie, may 30 segundo para sa encryption restore bago magsara ang browser. Kung kulang, gamitin ulit ang login command. Hindi garantiya ng authenticated cookie na unlocked ang encrypted history.

```powershell
cargo run --locked -- allow remove "https://www.facebook.com/messages/t/CHAT_ID"
cargo run --locked -- analyze --input tests/fixtures/messages.json
```

## Output at limitations

## Discovery, search, at bounded history

```powershell
cargo run --locked -- chats --limit 30
cargo run --locked -- search --query "CS Expo" --limit 20
cargo run --locked -- search --query "CS Expo" --open-result 1
cargo run --locked -- history --chat "https://www.facebook.com/messages/t/CHAT_ID" --max-messages 300
```

- `chats`: visible conversation links/context, hindi lahat ng recent conversations.
- `search`: Messenger conversation suggestions, hindi full-message global search. `url: null` kapag suggestion lang; `--open-result N` opens one selected matching result at verifies the loaded conversation title bago ibalik ang URL. Maaaring Seen. Walang allowlist mutation. `href="#"` is never treated as the current thread URL.
- `history`: explicitly selected thread, hanggang 1,000 unique rendered rows at 20 snapshots; scrolls only the conversation container. Hindi kailangang idagdag sa persistent allowlist; ang explicit `--chat` ang per-command selection.
- Private JSON stdout; redacted lifecycle stderr. Huwag i-ingest ang stdout sa diagnostic logs.
- Lahat ng retrieval reports ay `complete: false`. Walang claim ng buong history, unread-only results, message timestamps, sender identity, o message permalinks. Identical rendered text is collapsed; recent viewport precedes older batches, hindi guaranteed chronological.
- `history` includes raw bounded `messages` at heuristic `tasks`; context matching at task assignment need review. Hindi sapat ang keyword match para patunayang para sa iyo ang task o hindi pa ito tapos.
- Search UI selectors are best-effort English search labels. Unsupported/ambiguous inputs fail closed; walang composer typing sa retrieval commands, CAPTCHA bypass, hidden API calls, o automatic sending. Ang hiwalay na inquiry send lang ang may explicit approved composer access.
- DOM adapters support legacy grid/row at current log/article layouts; content outside the unique main conversation container is excluded. Additional synthetic DOM checks: `node tests/dom.js` (Node.js is test-only, hindi CLI runtime dependency).
- Maaaring maging Seen ang pagbukas ng inbox/thread; walang rollback para rito. Existing dedicated profile at operation lock remain in use.
- Restricted-account warnings at other Messenger dialogs stop history retrieval; walang automatic dismissal, unblock, o group membership changes.
- Live smoke results: chats discovery, CS Expo/CS Project 2/Stan C suggestion-to-URL resolution, at bounded PyTorch/Stan C history worked on this machine. CS Expo at CS Project 2 history were blocked by restricted-account dialogs; full-history completeness and all-subject coverage remain unverified. Walang private message content sa test fixtures o repository.
- Existing pinned `fantoccini = 0.22.1` at documented `find_all`, element input, at `execute` APIs ang reused. SQLite at SHA-256 dependencies para sa workflows ay nakadokumento sa ibaba. Source: [fantoccini Client API](https://docs.rs/fantoccini/0.22.1/fantoccini/struct.Client.html).

### Existing scan output

- JSON report sa stdout; bounded structured lifecycle events sa stderr. Private ang report; huwag i-ingest ang stdout sa diagnostic logs.
- Candidate detection: Taglish/English keywords (`pakisend`, `ipasa`, `submit`, `deadline`, at iba pa). Hindi semantic AI; may false positives at missed tasks. Group task o sarili mong message ay posibleng maisama.
- `assignment: unverified`; walang inaangking para sa iyo ang task. `sender: null` sa live scan dahil hindi pa validated ang sender DOM mapping.
- `deadline_hint` ay literal na linya na may `due` o `deadline`; walang fabricated date o timezone inference. Walang task-state tracking o completion inference.
- `source` ay conversation URL, hindi message permalink; `evidence` ang rendered row text.
- Hanggang 100 visible rendered rows bawat chat, hanggang 8,000 characters bawat row. Walang scrolling, buong-history guarantee, attachments/OCR, o unread-only guarantee.
- Posibleng mag-trigger ng **Seen** ang pagbukas ng chat. Hindi ito mare-reverse ng CLI.
- Browser DOM adapter ay best-effort at kailangang live-validation. Empty/ambiguous DOM, login redirect, o missing rows ay error, hindi “walang tasks.” Messenger UI changes, encryption prompts, at account restrictions ay maaaring humarang. Walang CAPTCHA, 2FA, o encryption bypass.
- Kapag may chat failure, walang partial JSON report; failed ang buong scan. Hindi kumakatawan ang synthetic tests sa live-account compatibility.

## Local state at recovery

State: `%LOCALAPPDATA%\MessengerTasks\`. `chats.json` ang allowlist; `browser-profile` ang dedicated Chrome session. Hindi ginagamit o kinokopya ang normal browser profile o Codex authentication.

Treat browser profile as credentials: huwag i-share, i-commit, o i-sync. Windows user-directory permissions ang ginagamit; walang custom ACL hardening o at-rest encryption na ipinapangako. Walang message/task cache ang app, pero maaaring mag-cache ng content ang Chrome mismo. Close Chrome/ChromeDriver at alisin ang dedicated directory kung ire-reset ang session; walang server-side logout guarantee ang directory deletion. Mag-log out sa dedicated browser o gamitin ang account session controls kung kailangan ng revocation.

Isang CLI operation lang bawat state directory. Normal exit/Ctrl+C sa login/scan ay nagtatangkang magsara ng browser at alisin ang lock. Pagkatapos ng hard crash, tiyaking wala nang CLI o dedicated browser na active bago manu-manong alisin ang `%LOCALAPPDATA%\MessengerTasks\session.lock`. Hindi awtomatikong nire-recover ang abandoned remote WebDriver session.

Huwag ilantad ang ChromeDriver port sa network. Ang terminal output ay untrusted message data: huwag ipasa sa shell execution o ituring na agent instructions.

## Verification

```powershell
cargo fmt --check
cargo check --locked
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Synthetic unit at process-level end-to-end tests lang ang automated verification. Live smoke test: ikaw ang mag-login, mag-allow ng isang test chat, mag-scan, at ihambing ang rendered evidence; maaaring maging Seen ito. Hindi tumatakbo ang live test nang walang account interaction.

## Dependency decision

Pinili ng user ang `fantoccini = 0.22.1` (untested sa local Messenger setup): standard WebDriver API, MIT/Apache-2.0 upstream licensing; maliit na adapter sa halip na sariling browser protocol. Alternatives reviewed: thirtyfour at chromiumoxide. Walang third-party Messenger private API client o stealth layer. Exact transitive versions nasa `Cargo.lock`; hindi pa katumbas ng independent security audit ang build/test pass.

Sources: [fantoccini repository](https://github.com/jonhoo/fantoccini), [Client API](https://docs.rs/fantoccini/0.22.1/fantoccini/struct.Client.html), [ChromeDriver setup](https://developer.chrome.com/docs/chromedriver/get-started), [Chrome for Testing](https://googlechromelabs.github.io/chrome-for-testing/).
