# The network's apps from the landing page: where to try it

gofractally/psibase#2438. A chain is running for this on the Rust node
(`psinode-rs`), booted 2026-12-07 from branch `claude/apps-on-www-2438`
(worktree `/Users/dlarimer/agents/app/apps-www`, build
`/Users/dlarimer/agents/app/apps-www-build`). Node and every package are of
that one tree.

## Open

| what | address |
|---|---|
| The landing page (start here) | https://www.apps.lvh.me:8751/ |
| Files | https://ipfs.apps.lvh.me:8751/ |
| Favor | https://favor.apps.lvh.me:8751/ |
| Exchange | https://exchange.apps.lvh.me:8751/ |
| Contacts | https://contacts.apps.lvh.me:8751/ |
| Profile | https://profiles.apps.lvh.me:8751/ |
| Wallet | https://tokens.apps.lvh.me:8751/ |
| Node admin | https://x-admin.apps.lvh.me:8751 (one-time password in `/tmp/apps-chain/admin-enroll-password.txt`) |

**Sign up**: open the landing page, press "Create your account" (or "Sign
in"), press the development provider's button under "New here?", choose a
name, make the passkey. You come back to the landing page signed in: the
home view, with "Apps on this network" at the top: Files, Favor, Exchange,
Contacts, Profile.

**Opening an app**: press its tile. The FIRST time each app is opened, the
network's sign-in page asks "Continue to <app>" and offers "Continue as
<your account>": one press, no name and no passkey. After that the tile
opens the app directly. Every app's page shows the account and a way back:
"Network home" in the account menu (Files, Contacts), in the header
(Profile), in the top bar (Favor), and the network's name in the top bar
(Exchange).

## What a new account can do without topping up

Billing is on, as DevDefault boots it. Sign-up gives a new account one
standard buffer of fuel (and 100 PSI that wait until the account accepts
PSI in the wallet). On that buffer the browser test does, as one new
account: a folder in Files, a contact (kept on the device: no fuel), a
display name in Profile, the Exchange's markets, Favor's first screen. It
also pays for small files, moves and copies in Files. It does NOT pay for a
file over 1 MiB (2 MiB go into one transaction). More fuel, from the
treasury the boot gave `prod`:

```sh
PSIBASE_HOST=apps.lvh.me /Users/dlarimer/agents/app/apps-www/tools/apps-demo/fuel.sh \
    /Users/dlarimer/agents/app/apps-www-build /tmp/apps-chain <your account>
```

## The node

- Binary: `/Users/dlarimer/agents/app/apps-www-build/rust/rust-node-target/release/psinode-rs`
- Data: `/tmp/apps-chain`. Log: `/tmp/apps-chain/node.log`. Pid file:
  `/tmp/apps-chain/psinode.pid`.
- Stop: `kill $(cat /tmp/apps-chain/psinode.pid)`
- Start again (the same chain, with what is on it):

  ```sh
  cd /Users/dlarimer/agents/app/apps-www-build
  PSINODE_RS_PREFIX=$PWD PSIBASE_ADMIN_ENROLL_PASSWORD=$(cat /tmp/apps-chain/admin-enroll-password.txt) \
  nohup ./rust/rust-node-target/release/psinode-rs /tmp/apps-chain --producer prod --host apps.lvh.me \
      --listen https://127.0.0.1:8751 --listen /tmp/apps-chain/socket \
      --tls-cert ~/.psibase-dev-ca-lvh/apps.lvh.me.pem --tls-key ~/.psibase-dev-ca-lvh/apps.lvh.me.key \
      >> /tmp/apps-chain/node.log 2>&1 &
  echo $! > /tmp/apps-chain/psinode.pid
  ```
- A new chain under another name (a new name and a new directory each time):

  ```sh
  PSIBASE_HOST=<name>.lvh.me PSIBASE_CA=$HOME/.psibase-dev-ca-lvh \
      /Users/dlarimer/agents/app/apps-www/tools/apps-demo/demo-chain.sh \
      /Users/dlarimer/agents/app/apps-www-build <free port> /tmp/<new directory>
  ```

  It boots DevDefault (which has the five apps), installs the sign-up
  service with the development provider, makes and funds the account it
  invites new accounts as, and turns the identity gate on.

## Tests

- NO WALK OF THIS DEMO AT PRESENT. `packages/user/Www/ui/e2e/apps.mjs` (a
  new account sees the five tiles at www, opens each app and does one small
  thing) is removed, with www's signed-in view: www is the same landing
  page for a visitor and for an account. What is walked now:
  `packages/user/Www/ui/e2e/landing.mjs <port>` (the landing page, sign-up
  from it, "Open Home") and `packages/user/Home/ui/e2e/home.mjs <port>` (a
  person's apps, opened from the dock), each in Chromium with a virtual
  passkey (`PSIBASE_HOST`, `PLAYWRIGHT_CORE`).
- `yarn test` in `packages/user/Www/ui`: what the landing page draws.
  `ctest -R 'Www-client-tests|rs-test-Www'`: the plugin with a played host,
  and the service on a test chain.
- `yarn test` in `packages/user/Contacts/ui`: the Contacts page.

## What does not work

- Favor has no address book on a chain: people are entered by account name
  (it used the legacy Profiles contacts list, which the Contacts app does
  not share with a page of another app).
- Contacts: another app asking to pick a contact or to look up names has no
  page yet (the mock's sections 5 and 6); "Go to Profiles" does not bring
  the user back.
- An app installed after the landing page was opened shows after a reload.
- Not tried: real Safari, a phone.
