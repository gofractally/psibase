# Client plugins spec: findings and proposed cleanup

This page checks [client-plugins.md](client-plugins.md) against the code on this branch, claim by claim, in
the areas where the spec contradicts itself or the code. It proposes edits to the spec and does not change it.
Line numbers refer to `client-plugins.md` as it stands beside this file.

**Summary**

- **14** contradictions or factual discrepancies are resolved by reading the code (Section 1).
- **7** items need a decision from Michael: terminology, design direction or policy (Section 2).
- Section 3 lists claims that were checked and found accurate, so a later pass doesn't repeat that work.

**Terminology**

- **legacy** — the pre-bytemaster-head architecture: the supervisor runtime, signing path, and `localStorage` key/session store that existed before `bytemaster/head`.

---

## Section 1: Contradictions and factual discrepancies resolved by code

The items are ordered by importance.

### 1. Browser signing keys live in the vault's origin, not in the legacy key store

**Contradiction / discrepancy**

- Lines 875–878 ("Signing in the browser stays where it is for now"): "the user's keys are in the legacy key store
  … The vault as its own origin (`vault.<network>`, running `vault.wasm`) is the design and is not built."
- Line 1607 ("Not built in the browser"): "the vault as its own origin".
- Line 2100 ("Where legacy code departs"): "keys held in the supervisor's own origin".
- Line 502 (Safari list): "the sealed records of the legacy key store are in that same `localStorage`".
- These conflict with principle 5 (line 55), which describes the vault origin, and with the code.

**What the code shows**

- `packages/user/Vault/README.md`: "The key vault of a network, on an origin of its own: `vault.<root>` … where the
  signing key is kept in this browser. No app, no plugin and not Supervisor ever holds a key."
  The site has pages `/`, `/passkey.html`, `/frame.html`, `/cli-login.html`, `/grant.html` and `/enter.html`, each with its own CSP
  (`packages/user/Vault/site-settings/_csp`, `_csp-paths`).
- `packages/user/Vault/ui/src/keystore.ts`: "The private keys it signs with are here, on the vault's origin, and are
  used here: what goes back is a signature." Active keys derived from the passkey, and imported keys, sit in the
  vault origin's IndexedDB under non-exportable wrapping keys.
- `packages/user/Supervisor/ui/src/supervisor.ts`, `sign()`: the legacy `host:crypto` `sign` sends `ks/sign` (digest
  and public key) to the vault's frame and waits for the signature. The supervisor does not hold the private key.
- What stays legacy is the path that builds the transaction. `Supervisor.hostSubmit` (`src/host-entry.ts`,
  `src/legacy-start.ts`) still packs it through the legacy `transact` plugin and has the vault sign the
  digest. The vault doesn't yet see the transaction itself (`ks/sign-tx` is named as future in `supervisor.ts`).
- The *session* records (who an app is entered as, and the query token) are still the legacy key store's sealed
  records at the supervisor origin (`host/session-reader.ts`, `host/token-reader.ts`).

**Proposed edit to client-plugins.md**

- Lines 875–880: replace with: "*Signing in the browser:* the user's keys are in the vault, on its own origin
  (`vault.<network>`, `packages/user/Vault`), and nothing else holds them. A client plugin's transaction is still
  packed by the legacy `transact` plugin (`Supervisor.hostSubmit`). The vault signs its digest (`ks/sign`), and
  the frame compares the bytes with the checked list before the push. In the host-only frame the legacy supervisor
  is imported at the first transaction (`src/legacy-start.ts`). The vault being shown the transaction itself
  (`ks/sign-tx`) is not built."
- Line 1607: remove "the vault as its own origin" and add "the vault signing the transaction it is shown (`ks/sign-tx`)".
- Line 2100: replace "keys held in the supervisor's own origin" with "who an app is entered as, and the query token,
  kept in the supervisor's own origin (the legacy key store's sealed records)".
- Line 502: say "the legacy key store's sealed session records". Those records hold sessions, not signing keys.

### 2. "What is built" says the browser host and other built parts are "not started" or "not wired"

**Contradiction / discrepancy**

- Lines 1897–1899: "Not started: the browser host; moving the web wallet onto the client plugin; serving the modules
  from packages …; the passkey hand-off; `gupsi`."
- Lines 1892–1895: "Built but not exercised by any host: `supervisor.wasm`'s interface for a host that is not Rust …
  Written and not wired to anything: the view API for a web page (`client-plugin.ts`, on the side branch
  `claude/web-view-api`)."
- Both conflict with "The hosts" (lines 805–935), which describe the browser host as running. They also conflict
  with line 1500 ("`clientPlugin()` in common-lib: calls, events, state, sessions, `onPresent`") and with lines
  936–941 (the hand-off and `cli-login.html` "built").

**What the code shows**

- The browser host exists and runs. Its code is `packages/user/Supervisor/ui/src/host/host.ts`, `host/broker.ts`,
  `host/frame.ts`, `host/worker.ts`, `src/host-entry.ts` and `host.html`, with `e2e/client-host.mjs` and the `host-*.test.ts` suites.
- `host/broker.ts` drives `supervisor.wasm` through the non-Rust interface in `rust/psibase_broker/src/wasm.rs`
  (`start`, `add_plugin`, `set_fuel_app`, `fuel_loaded`, `host_lists_verifiers`, `set_verifiers`, `call`,
  `presentation_undecided`, `host_reply`, `tick`, …), so that interface is exercised. Two claims still hold:
  it exports no `sign` and no `end_presentation`.
- `packages/user/CommonApi/common/packages/common-lib/src/client-plugin.ts` is on this branch. `clientPlugin(`
  is used by `packages/shared-ui/lib/host-session.ts`, `host-only.ts`, `supervisor.ts`, the hooks
  `use-branding.ts` and `use-switch-account.ts`, and `packages/user/Chat/ui/src/identity.ts`.
- The passkey hand-off to the terminal is built: `rust/clpsi/src/handoff.rs`, `signin.rs`, and
  `packages/user/Vault/ui/src/cli-login/` (`page.ts`, `cli-login-link.ts`, `hpke.ts`, `terminal-secret.ts`).
- Some packages already ship their client plugin. For example, `packages/system/MultiAuth/ui/roles-ui.cmake` packs
  `/client/client-plugin.wasm` for MultiAuth, Roles and AuthSig.

**Proposed edit to client-plugins.md**

- Lines 1892–1899: delete "Built but not exercised by any host" and replace it with "`supervisor.wasm`'s interface for a
  host that is not Rust (`rust/psibase_broker/src/wasm.rs`) is what the browser host drives (`host/broker.ts`); it does not
  carry `Broker::sign` or `end_presentation`." Delete the `claude/web-view-api` sentence; line 1500 already covers
  `clientPlugin()`.
- Shorten the "Not started" list to what really isn't built: "moving the web wallet onto the client plugin;
  serving every app's modules from its package (some packages ship `/client/client-plugin.wasm` already; others are
  uploaded by `tools/clpsi-demo`); `gupsi`." Remove "the browser host" and "the passkey hand-off".

### 3. `cli-login.html` is both "built" and "NOT built"; the `claude/clpsi-next` section describes code that is on this branch

**Contradiction / discrepancy**

- Lines 938–941: `cli-login.html` is "built: `packages/user/Vault/ui/src/cli-login`".
- Lines 1785–1786: "NOT built: the page itself (`supervisor`'s `cli-login.html`, its owners')".
- Line 1747: "On the branch `claude/clpsi-next` (terminal only …)" introduces a list of features as if they were off this branch.

**What the code shows**

- The page is built in the vault: `packages/user/Vault/ui/src/cli-login/page.ts` and `/cli-login.html`, with CSP
  `form-action http://127.0.0.1:*`, `frame-ancestors 'none'` (`packages/user/Vault/site-settings/_csp-paths`).
  Supervisor also serves `/cli-login.html`, with a narrow CSP, as the address that sends the visitor on
  (`packages/user/Supervisor/site-settings/_csp-paths`).
- The features listed under `claude/clpsi-next` are present here: `rust/clpsi/src/handoff.rs`, `signin.rs`,
  `rust/clpsi/tests/cli_login_page.py`, `rust/clpsi/tests/cli-login-vector.txt` and `clpsi sign-in --test-key`.
  No branch named `claude/clpsi-next` exists on gofractally/psibase.

**Proposed edit to client-plugins.md**

- Line 1747: replace "On the branch `claude/clpsi-next` (terminal only; …)" with "In the terminal (each covered by
  `wallet_test.py` and native tests):".
- Lines 1785–1787: replace "NOT built: the page itself (…), and creating an account from the terminal" with "The page
  is `vault`'s `/cli-login.html` (`packages/user/Vault/ui/src/cli-login`). NOT built: creating an account from the terminal".

### 4. The host's record of standing-permission grants: the spec says both "the host must hold its own record" and "the host keeps no record"

**Contradiction / discrepancy**

- Lines 1505–1507 (logging one app out): "the granting app must be entered as the same user, **and the host must hold
  its own record of the grant**".
- Lines 489–492 (Safari list): "the host's record of a standing permission (IndexedDB) … a second reason STANDING is refused there".
- Lines 519–526 ("Whose the decision is") and 1586–1590: "The host keeps no record of its own that a permission was
  given …" and "`host::vouch` / `host::unvouch` were removed".

**What the code shows**

- `packages/user/Supervisor/ui/src/host/consent.ts`: STANDING passes on `under` (the broker's word) plus
  `enteredAs(s) === u`. The comment at the joined-action check says: "No record of this host's is read."
  `ConsentStores` has no store for grants. It has `enteredAs`, `verifiers`, `ownKeys` and `autoFill`.
- No `vouch` or `unvouch` host call exists in `rust/psibase_client_plugin`, `rust/psibase_broker` or the Supervisor host.
  One stale mention is left in a test stub: `packages/user/Tokens/client-plugin/tests/callers.rs` matches
  `"vouch" | "unvouch"`.
- A grant is a row of the owning plugin's own persistent table (tokens' `Standing` / `StandingTo`, Profiles'
  `Permission`, accounts' `Trusted`), kept by the host's generic tables (`host/tables.ts`) but not read by the check.

**Proposed edit to client-plugins.md**

- Lines 1505–1507: replace "and the host must hold its own record of the grant" with "the grant itself is the owning
  plugin's row and its word (`under`); the host keeps no record of it".
- Lines 489–492: replace that bullet with "a client plugin's persistent tables, including the rows that hold its
  standing permissions, are apart under each app's page; together with the session (line 469) this is why STANDING
  is refused there". The bullet that follows (line 493) already says this for persistent tables, so the two can merge.

### 5. Fuel: what the host checks, the default, and the deadline aren't stated as the code has them

**Contradiction / discrepancy**

- Lines 268–269: "If the user has auto-fill and their fuel is low, that plugin adds …". Read with line 273 ("their
  auto-fill setting on the device is their word"), it suggests the host only signs a refill when fuel is low.
- Line 275: "The plugin has a few seconds".
- The spec doesn't say what applies when the device keeps no setting, or what bound the host enforces.
- In code, the header comment of `consent.ts` says the amount is bounded by "the capacity of the user's own auto-fill
  setting **on the chain**". `readAutoFill` in the same file says "THE SETTING IS THE DEVICE'S".

**What the code shows**

- `packages/system/VirtualServer/client-plugin/src/lib.rs`:
  - `AutoFill` is a persistent table the host keeps per device.
  - `AutoFill::default_setting()` is **on**, `DEFAULT_THRESHOLD_PERCENT = 20`, and level = the account's first fuel.
  - `top_up` adds a refill only if `refill(balance, capacity, threshold) > 0`. `REFILL_MEMO` = "Refilling resource buffer".
  - The service's own `conf_buffer` row "is read by nothing here".
- `packages/user/Supervisor/ui/src/host/consent.ts`:
  - `readAutoFill` reads the resource app's row from the host's tables. With no row it uses `NOTHING_KEPT` =
    `{ on: true, thresholdPercent: 20, topUp: 0n }`.
  - `fuelShape` checks the two-action shape, whose balance and whose fuel (kind `KIND_FUEL = 31`), the billing
    token, `0 < amount <= capacity`, and memo = `FUEL_MEMO`.
  - **It does not check that the fuel is low, or that the amount is at most what is missing.** Nothing in the host,
    the broker or the plugin limits how often a refill is added. The bound is per refill.
- `rust/psibase_broker/src/broker.rs`: `FUEL_TIMEOUT_MS = 8_000`; `TOP_UP = "top_up"`.
- The plugin's module comment says fuel sits at "`vserver.<account>`, type 2 at the token service". The host's
  `KIND_FUEL` is 31. That comment needs a code-side fix, outside this spec.

**Proposed edit to client-plugins.md** (add after line 278)

"*What the host holds a refill to* (`host/consent.ts`, `fuelShape`, `readAutoFill`): exactly `tokens.transfer` then
`vserver.refresh_res()`. The transfer goes from the user's own balance into the user's own fuel, in the billing token,
of more than 0 and at most the top-up level, with the memo `REFILL_MEMO` and nothing else. The setting is the device's
row of the resource app's plugin (`AutoFill`). With no row it is on, below 20 percent, up to the account's first
fuel. The host does not check that the fuel was low, and nothing bounds how often a refill rides a transaction:
the plugin decides that (`refill`). The plugin has 8 seconds (`FUEL_TIMEOUT_MS`)." Change "a few seconds" on line
275 to "8 seconds". Whether to add a host-side bound is open question 2.

### 6. The hand-off page's warning quoted in the spec isn't the page's text, and "no way to take this back" overstates it

**Contradiction / discrepancy**

- Lines 1001–1005 quote the page: "… Replacing the signing key does not take that back. **There is no way yet to take
  this back.**"
- Lines 1046–1050 and 1115–1116 say the terminal's vault forgets the secret when it stops or the terminal is signed out.

**What the code shows**

- `packages/user/Vault/ui/src/cli-login/page.ts` (the consent text) ends: "Replacing the signing key does not take that
  back. The terminal's vault keeps that secret in its memory only, never in a file: it is gone when that vault stops
  or you sign the terminal out." It doesn't contain "There is no way yet to take this back".
- `packages/user/Vault/ui/src/cli-login/terminal-secret.ts` says the same: replacing the signing key "does NOT take P
  back. Stopping the terminal's vault, or signing the terminal out, does."
- Nothing lets the account revoke a terminal's copy of the secret from elsewhere: there is no remote revocation.

**Proposed edit to client-plugins.md**

- Lines 1001–1005: quote the page's actual text, or point at `page.ts` instead of quoting it. Then add: "Only that
  terminal can forget it, by stopping its vault or signing out. Nothing yet takes it back from another device
  (`APP-KEYS-DESIGN.md`, revocation)."

### 7. The host-only frame's content policy: the spec says "no … frames"; the policy allows two

**Contradiction / discrepancy**

- Lines 852–859: the host-only frame's policy is "`default-src 'none'`, scripts and connections as the legacy frame's, no
  styles, images, fonts, **frames** or forms". Its `frame-src` becomes `'self'` only later.

**What the code shows**

- `packages/user/Supervisor/site-settings/_csp-paths`, `/host.html` has:
  - `default-src 'none'`;
  - `script-src 'self' 'wasm-unsafe-eval' blob:`;
  - `worker-src 'self'`;
  - `connect-src 'self' blob: {{root}} *.{{root}} ws://x-events.{{root}} wss://x-events.{{root}}`;
  - `frame-src vault.{{root}} supervisor.{{root}}/outside.html`;
  - `frame-ancestors {{root}} *.{{root}}`;
  - `form-action 'none'`.
- `blob:` in `script-src` and `connect-src` is as the spec says. It matches the default `_csp` (legacy frame), which
  additionally allows `frame-src {{root}} *.{{root}}`.
- The frame embeds the vault's frame (signing, `ks/*`) and the outside-request frame (`outside.html`, whose own
  policy is `connect-src https:`).

**Proposed edit to client-plugins.md**

- Lines 852–854: replace with "The host-only frame has a content policy of its own (`default-src 'none'`, scripts and
  connections as the legacy frame's, `worker-src 'self'`, no styles, images, fonts or forms; frames: only the vault's
  (`vault.<network>`) and `supervisor.<network>/outside.html`)." Then fix the narrowing sentence (lines 857–859) to
  match open question 5.

### 8. Safari STANDING refusal: the behaviour is right, but the stated condition for lifting it is stale

**Contradiction / discrepancy**

- Lines 469–473: "STANDING is REFUSED on WebKit until **signing** and these records are at the vault's origin."
  Signing keys are already at the vault's origin (item 1).

**What the code shows**

- `packages/user/Supervisor/ui/src/host/frame.ts`, consent `stores().enteredAs`: if the sealed session record can't be
  read ("WebKit without the key's cookie"), the page's own app is asked of the legacy key store. For any other app
  it returns `undefined` ("another app's session cannot be established, and is not assumed"). The STANDING branch
  of `consent.ts` therefore fails at `enteredAs(s)`.
- There is no user-agent check. The refusal follows from the record not being readable, so it fails closed.
- The vault origin is itself partitioned under each top-level site in Safari (`packages/user/Vault/README.md`,
  "Two ways the frames work"; `host/vault-keys.ts` / `host/app-keys.ts` error `VAULT_APART`).

**Proposed edit to client-plugins.md**

- Line 473: replace with "so STANDING is refused on WebKit: the check finds no session for `s` (`host/frame.ts`,
  `enteredAs`) and fails closed. There is no browser test; it follows from the record not being readable. What
  lifts it is open (gofractally/psibase#2376); the vault's origin is apart under each site in Safari too." Where
  the records should live is open question 4.

### 9. The denylist in the spec omits `key-roots` and misstates how `setcode` is listed

**Contradiction / discrepancy**

- Lines 570–574 list: `auth-*`, `accounts`, `setcode`, `staged-tx`, `packages` and `transact`, and say "Their
  actions are sent only from their own apps' pages (OWN)."

**What the code shows**

- `packages/user/Supervisor/ui/src/host/consent.ts` has:
  - `DENIED = {accounts, staged-tx, packages, transact, key-roots}` and `DENIED_PREFIX = "auth-"`;
  - `FRONT = { setcode: "accounts" }`, and `denied(service)` judges a service as its front's.
- So `setcode` is denied because its front `accounts` is, and it has no page of its own ("nothing is signed for
  one, at any address").
- `key-roots` actions are sent only by the origin's own code: the publication suffix and the dock's remove, in
  `host/publish-roots.ts`. They never come from an app's page.

**Proposed edit to client-plugins.md**

- Lines 572–574: list "`accounts` (and `setcode`, whose actions are `accounts`'s: it names it as its front and has
  no page), `staged-tx`, `packages`, `transact`, `key-roots`".
- Then add: "`key-roots`'s actions are never an app's: the host adds them itself (the publication suffix, and the
  person's remove in the dock)."

### 10. Terminal broker process: stage 1 says "a second terminal attached" isn't built; stage 2a/2b says it is

**Contradiction / discrepancy**

- Lines 1971–1975 (stage 1 entry): "NOT built (stages 2 to 4): a second terminal attached (today it runs a broker of
  its own …), views per terminal outside the broker …".
- Lines 1976–1980 (stage 2a and 2b) and 1390–1391: every attended terminal of a user attaches to the one process,
  and views run outside the broker.

**What the code shows**

- `rust/clpsi/src/brokerd.rs` `serve`, `rust/clpsi/src/views.rs` and `driver.rs` `Terminal`: several terminals
  attach to one process.

**Proposed edit to client-plugins.md**

- Lines 1971–1973: cut the NOT-built list down to what stage 2a/2b's entry still lists as missing (lines 2030–2033:
  `clpsi call` / `session` attached, stage 2c's cross-terminal display, multi-process tests). Delete "a second
  terminal attached (today it runs a broker of its own, as below)" and "views per terminal outside the broker".

### 11. Terminal broker socket path: the decided text and the code disagree

**Contradiction / discrepancy**

- Lines 1396–1398: the process "listens on `<home>/<chain>/<user>/broker.sock`".
- Lines 1926–1928 and the note at 1392–1393: the socket is `<home>/broker/<digest of chain and user>.sock`.

**What the code shows**

- `rust/clpsi/src/brokerd.rs` `socket_path`: `<home>/broker/<16 hex digits>.sock`, the digits being SHA-256 of
  `"{chain}/{user}"`. The lock is `<home>/<chain>/<user>/broker.lock`. `<home>` is `~/.clpsi` or
  `$CLPSI_HOME` (`rust/clpsi/src/config.rs`).

**Proposed edit to client-plugins.md**

- Line 1398: replace with "listens on `<home>/broker/<digest of chain and user>.sock` (a socket's path is bounded: 104
  bytes on macOS), where `<home>` is `~/.clpsi` or `$CLPSI_HOME`".
- Lines 1392–1393: drop "and for the one place the built thing departs from this text: the socket's path".

### 12. Evidence is described as "a candidate, not on head", but it is on this branch

**Contradiction / discrepancy**

- Line 1446: "**Evidence in a transaction (a candidate, not on head when this was written)**".
- Line 1452: "*The browser host's side (a candidate)*".

**What the code shows**

- `rust/psibase_client_plugin/src/host.rs`: `submit_with(actions, evidence)`, plus `MAX_EVIDENCE` = 8,
  `MAX_PROOF` = `MAX_PROOFS_TOTAL` = 1 MiB and `MAX_CLAIM` = 64.
- `rust/psibase_broker/src/wasm.rs`: `host_lists_verifiers` and `set_verifiers`.
- `packages/user/Supervisor/ui/src/host/verifiers.ts`, and the evidence checks and `signerOutOfBounds` in `host/consent.ts`.

**Proposed edit to client-plugins.md**

- Lines 1446 and 1452: drop "(a candidate, not on head when this was written)" and "(a candidate)". Keep the rest of
  the entry as the description of what is built.

### 13. pql and Forum's terminal view are described as "on `claude/forum`, not on head", but both are on this branch

**Contradiction / discrepancy**

- Lines 1614–1615: "a pql request is carried on `claude/forum`".
- Line 1700: "**pql (a candidate on `claude/forum` …; not on head)**".
- Line 2078: "**Forum's terminal view (a candidate on `claude/forum` …; not on head …)**".

**What the code shows**

- `packages/user/Supervisor/ui/src/host/pql.ts`, `host/pql-fixture.json` and `host/pql.test.ts` exist.
- `packages/user/Forum/query-service/src/lib.rs` serves pql.
- `packages/user/Forum/cli-view` exists.
- No branch named `claude/forum` exists on gofractally/psibase.

**Proposed edit to client-plugins.md**

- Lines 1614–1615: say "(pql: see below)".
- Line 1700: make the heading "**pql.**".
- Line 2078: make the heading "**Forum's terminal view** (not yet run under `clpsi` against a node)".

### 14. "What is built" has a stale date header and narrates history with commit identifiers

**Contradiction / discrepancy**

- Line 1444: "On `bytemaster/head` as of 2 December 2026". Entries below it describe later work (dated 10 and 16
  December).
- Two entries cite commit identifiers and "on head since …" (the "Consent step one" entry at line 1566, and the
  tokens node-queries entry at line 1811).
- Many entries narrate when things landed. That breaks the rule for these docs: describe the current state only.

**What the code shows**

- Items 2, 3, 12 and 13 show the section no longer tracks the branch.

**Proposed edit to client-plugins.md**

- Line 1444: replace with "What this branch has:" and give no date.
- Remove the commit identifiers and "on head since" or "landed in" phrases at lines 1566 and 1811.
- Remove history phrases across the section ("(2026-12-10 …)", "was removed on …", "unchanged here", "before #2425 …"),
  keeping only what is true now.

---

## Section 2: Open questions for Michael (terminology, design or policy)

These aren't factual errors. Each needs a decision before the spec can say one thing.

### Q1. Does "the vault" in the browser mean `vault.wasm`?

- **Conflicting passages:** principle 5 (line 55) and the parts table (line 33) say the vault "runs `vault.wasm`" in both
  hosts. Line 877 says the same of `vault.<network>`.
- **Code:** the browser vault is a small TypeScript site (`packages/user/Vault/ui`, no wasm). `vault.wasm` is the
  terminal's (`rust/psibase_vault`, run by `rust/clpsi/src/vaultd.rs`). The two share derivations: the same P,
  roots and settings keys.
- **Options:**
  - (a) Keep `vault.wasm` as the target for both hosts and mark the browser vault as JS for now.
  - (b) Redefine "vault" as a security domain with a shared contract, and drop `vault.wasm` from the browser row.
  - (c) Plan to port the browser vault onto `vault.wasm`.
  - OBSERVATION: the CLI/terminal uses vault.wasm, but the browser vault is TypeScript rather than vault.wasm.
  - EXPLORATION NEEDED: exploring using vault.wasm in the browser for parallel architecture.

### Q4. Safari: where should session and grant records live, and is permanent STANDING refusal acceptable meanwhile?

- **Passages:** lines 469–509 (Safari keeps storage apart; "Where these records should live … is open",
  gofractally/psibase#2376).
- **Code:** see item 8. Moving records to `vault.<network>` alone doesn't help, because the vault's origin is
  partitioned under each site in Safari too (`Vault/README.md`).
- **Options:**
  - (a) Keep the records on the node, as upstream did for the legacy store (gofractally/psibase#2134).
  - (b) Use the cookie-backed record, cookies being the one store shared across apps' pages.
  - (c) Accept that STANDING is refused on Safari indefinitely, and say so to users.

### Q5. When does the host-only frame's policy narrow, now that keys are in the vault?

Even though signing keys have moved to the vault, the host-only frame still keeps a wide content security policy because it loads the legacy supervisor runtime on the first transaction. Note: `bytemaster/head` carries two supervisor runtimes side by side — the legacy supervisor runtime, which loads transact plugins through blob URLs, and the new client-plugin host. Every transaction currently packs and submits through the legacy path. A vault-side replacement that packs and hashes directly is mentioned only as future work.

### Q6. Terminology: "vault" and "legacy key store" (retiring standalone "key store")

- **Decision (adopted):** reduce key-storage terminology to exactly two terms and retire "key store" as a standalone term:
  - **vault** — the new architecture's key storage on `bytemaster/head`, where signing keys live in the vault's own security domain.
  - **legacy key store** — the pre-bytemaster-head store in `localStorage` that held signing keys and sealed session records.
- **Spec cleanup:** in `client-plugins.md`, replace every standalone use of "key store" (not part of "legacy key store") with "vault" where it refers to the current signing-key location, or with "legacy key store" where it refers to the old store (for example at lines 443, 448, 1603 and the other standalone mentions).

### Q7. "What is built": form and ownership

- **Passage:** line 1442, "What is built (keep this current)". It mixes current state, dated history, side-branch
  candidates and commit identifiers (items 2, 3, 12, 13 and 14).
- **Options:**
  - (a) Rewrite it as a current-state table: area, built or not, files, tests. Have whoever merges a change update it.
  - (b) Move status out to a separate tracked file or issue, and keep only design in this page.
  - (c) Keep the prose, apply the item-14 cleanup, and assign an owner.

---

## Section 3: Checked and accurate (no change proposed)

- **Plugin imports and exports:** `psi.send`, `psi.log` and `psi.now_ms`; exports `alloc`, `deliver`, `schema` and
  `memory` (`rust/psibase_client_plugin/src/lib.rs`, `rt.rs`).
- **Evidence bounds:** the contract's (8; 1 MiB; 1 MiB; 1–64 bytes), and the browser signer's (262,144 per proof;
  1,048,576 for claims and proofs together). See `host/consent.ts` `SIGNER_MAX_PROOF` / `SIGNER_MAX_EVIDENCE_BYTES` and
  `packages/system/Transact/plugin/shared/open_tx_table.rs` `add_evidence`.
- **Denylist prefix:** `auth-` is matched at the start of the name (`DENIED_PREFIX`).
- **Refill memo:** `FUEL_MEMO` / `REFILL_MEMO` are the same text and pinned by test.
- **Fuel app setting:** `$CLPSI_FUEL_APP`, and the browser's `set_fuel_app`.
- **Terminal home:** `clpsi`'s home is `~/.clpsi` or `$CLPSI_HOME`. The broker process is started with `setsid`; the vault
  process is not detached when a terminal's own process starts it.
- **HPKE conformance:** `hpke_is_rfc_9180s_by_its_appendix_a_3_1` in `rust/clpsi/src/handoff.rs`, and
  `rust/clpsi/tests/cli-login-vector.txt`.
- **Undecided presentations:** `Broker::presentation_undecided` exists, exported in `wasm.rs`.
- **Files and commands:** every repository path the spec names in full resolves on this branch, apart from the two
  side branches in items 3 and 13. Every `clpsi` subcommand the spec names is in `rust/clpsi/src/main.rs`
  (`open`, `login`, `logout`, `whoami`, `send`, `sign-in`, `key`, `call`, `session`, `describe`, `apps`,
  `vault` and `broker`).

## Observations for later handling

### Q2. Should the host bound refills beyond the shape?

- **Conflicting passages:** line 268 ("if … their fuel is low") versus `consent.ts`'s "THE SHAPE IS THE PROTECTION, and the
  only one".
- **Code:** see item 5. The host checks only `amount <= level`. It doesn't check that the balance is below the
  threshold, and nothing limits how often a refill is added. A faulty or compromised resource-app plugin, which also
  writes the device row, could move up to the level on every transaction. The tokens only go into the user's own
  fuel, and fuel can't be withdrawn back to the balance.
- **Auto-fill is on by default when the device keeps no row.**
- **Options:**
  - (a) Accept, and say so in the spec.
  - (b) Have the host also read the fuel balance and refuse a refill above `level - balance`.
  - (c) Add a per-session or per-time cap on refills in the broker or host.
  - (d) Make auto-fill off by default until the user turns it on.

### Q3. Terminal hand-off: vault secret, paste fallback, revocation

- **Passages:** lines 1036–1067 (the vault secret P is handed over; the owner's ruling "a terminal is trusted like a
  browser"); 1105–1111 and 1189–1190 (the paste fallback; "what would remove the risk … having no paste at all");
  1116 (revocation open).
- **Code:** `terminal-secret.ts` hands P itself. `signin.rs` offers paste when the listener can't bind or times
  out (`Stage::Paste`). There is no remote revocation.
- **Options:**
  - (a) Keep as decided.
  - (b) Hand a terminal-scoped key, derived and revocable, instead of P.
  - (c) Remove the paste path.
  - (d) Add a way to revoke a terminal's copy, for example a rotation of P's derivation epoch.

### Core WebAssembly modules and psio schema (no Components or WIT)

- All wasm modules in the new architecture are plain core WebAssembly modules, not WebAssembly Components.
- There is no transpilation of wasm modules.
- WIT files are completely eliminated — there are no `.wit` files anywhere in the architecture.
- The psio schema replaces WIT as the typed interface, with each plugin exporting a schema of its methods, events, and tables via a dedicated `schema` export generated from Rust declarations at build time.
