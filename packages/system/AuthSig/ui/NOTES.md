# The account page (auth-sig's own page): notes

Served from auth-sig's files (`/site`): `ui/site/*`, plus `plugin.wasm`, `client/client-plugin.wasm`
(AuthSig/client-plugin) and `cli/cli.wasm` (AuthSig/cli-view).

## What is real, what is sample

- Sign-in & security: REAL (auth-sig's record through the plugin's `queries` interface; partner answers
  through the plugin's `partner` interface). `ui/site/security-data.js` is the one module.
- People, Waiting: SAMPLE, behind the one module `ui/site/hooks.js` (typed as the service contract,
  `SAMPLE = true`). The swap to auth-multi is that module.
- Each tab says which ("Live data from this network." / "Sample data…"): `dataNote` in main.js.

## Not possible today, and what it needs

1. "Replace owner key" is shown disabled. auth-sig has `requestOwnerChange`, but nothing sends it. The
   owner key signs only in Account & keys (Supervisor sign-in page). The addition, for a later shared change:
   file `packages/user/Supervisor/ui/src/sign-in/manage.ts`, beside `rotateActive`, an action `replaceOwner`:
   `const fresh = await accountKeys(unlocked, name, record.owner.seq + 1n, 0n)` then
   `owner(name, keys, "requestOwnerChange", { owner: spec(fresh.owner), active: spec(fresh.active) })`,
   a button "Replace owner key" in the manage step, and the device record updated when the change takes
   effect (after the pause). The same step needs `requestDelays` for the wait lengths (shown read-only here).
2. "Changed N times, last <date>" and key labels: auth-sig keeps neither. Left out. Needs from the
   service: a change count and time per key, and a label.
3. Home frames an app only if it is in the person's list, the store, or is `supervisor`
   (`Home/ui/src/arrive.ts`, `mayFrame`). There is no "producers control the account" rule on head, so
   on the scratch chain auth-sig is listed in the store and pre-added (`appstore.setPreAdded`).
4. An account made through an invite has no device record at the sign-in page: Account & keys shows
   "Log in" until the person has logged in there once. The walk does that log-in.
5. The page uses the legacy plugin (`auth-sig:plugin` through the supervisor): Chromium and Safari, not
   Firefox. The client plugin (AuthSig/client-plugin) has the same reads for the terminal; the page should
   move to it, and the query text to pql when auth-sig offers it. Query text lives in one place per plugin
   (`plugin/src/helpers.rs` STATUS_FIELDS; `client-plugin/src/lib.rs` status_query/partner_query).
6. CMake: the page's files are SITE lines of the AuthSig package. The client plugin and terminal view
   have no CMake rule yet (they are members of packages/user's workspace; build
   `-p auth-sig-client-plugin -p auth-sig-cli-view --target wasm32-unknown-unknown`). No cmake build was run.

## Checks

- `cargo test --target <host> -p auth-sig-client-plugin -p auth-sig-cli-view` (from packages/user).
- `ui/e2e/account-page.mjs`: the walk in headless browsers (two people, invite, real cards, a recovery
  partner change asked by B and confirmed by partner A; an owner change cannot be asked, see 1).
  Planted faults that fail by name: partner-lies, details-leak, confirm-nothing, no-reread, sample-as-live
  (scratch runner: forum-build/roles-page/{deploy.sh plant <name>, walk.sh, faults.sh}).
- Terminal: `clpsi open auth-sig` (read-only status; `d` details, `r` read again).
