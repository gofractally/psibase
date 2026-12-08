# The Resources page: where to see it

gofractally/psibase#2445. A chain is running for this on the Rust node
(`psinode-rs`), booted 2026-12-07 from branch `claude/vserver-ui` (worktree
`/Users/dlarimer/agents/app/vserver-ui`, build
`/Users/dlarimer/agents/app/vserver-ui-build`). Node and every package are of
that one tree. DevDefault, billing on.

| what | address |
|---|---|
| The Resources page | https://vserver.vsui.lvh.me:8809/ |
| The landing page (its apps list has "Resources") | https://www.vsui.lvh.me:8809/ |
| The terminal page (Resources, then `d` for Disk) | https://cli.vsui.lvh.me:8809/ |
| Files (to store and unpin something) | https://ipfs.vsui.lvh.me:8809/ |

## Steps

1. Open https://vserver.vsui.lvh.me:8809/. The network sends a visitor to its
   sign-in page first (its pages are for its accounts).
2. Under "New here?" press the development provider's button, press its
   button again on the sign-up page, type any handle and approve, choose a
   name, make the passkey. You come back to the Resources page signed in.
   (A passkey belongs to the browser that makes it: this is your own account,
   not one of the test's.)
3. A new account has 122 PSI of fuel, and a megabyte costs about 3,300 PSI on
   this chain, more while the surge is up. Give your account fuel from the
   chain's treasury, then press "read again" at the top of the page:

   ```sh
   PSIBASE_HOST=vsui.lvh.me bash /Users/dlarimer/agents/app/vserver-ui/tools/apps-demo/fuel.sh \
       /Users/dlarimer/agents/app/vserver-ui-build /tmp/vserver-ui/chain <your account>
   ```

4. In "Reserve disk": type an amount in MB, read the three parts of the
   price, press "Reserve". Your positions and the history show it.
5. Store a small file in Files (or in the terminal page: Files, `u`), then
   unpin it; come back and press "read again". The history shows a "Use"
   from your reservation and a "Free", neither with tokens.
6. "Give back" in the same panel: what it quotes is what the history then
   says you were paid.

## What you will see

- **Tiles**: the price now of CPU, network and disk, the surge fee, the
  allocation, the index.
- **Charts**: ONE DAY each. The chain is minutes old, so every chart has a
  single column (8 Dec, UTC): a dot for a price, one band for the
  allocation, one candle for the surge fee. Nothing was made up to fill
  them. The ranges 7 d, 30 d, 90 d and 1 y all show that one day.
- **The surge fee is up**, for real: the test's accounts reserved 2 MB each
  within a few minutes, against a target growth of 88.5 MB a day averaged
  over a minute. It was 64% of the curve's price at the last run and falls
  by itself (it halves in about an hour of quiet). The candle shows the
  day's rise from nothing.
- **The pool of freed disk**: a fraction of a kilobyte, from the test's
  unpinned files ("freed and waiting" on the allocation tile; "To the pool"
  and "From the pool" rows in the test accounts' histories).
- **The disk index is wrong** on this chain (millions of PSI per MB against a
  spot price of 3,300): a fault of the service on a chain younger than the
  index's window, reported.
- **Not built, and saying so in their places**: the index-and-market chart,
  "Trade disk price", "Fund the pool", "Proposals", "History of changes".
  "Parameters now" is to read.

The accounts the browser test made (`disk` and six letters each) have
reservations, uses, frees and give-backs; their passkeys were in the test's
browser and are gone, so their own pages cannot be opened.

## The node

PID 62391 (also in `/tmp/vserver-ui/chain/psinode.pid`).

```sh
# stop
kill $(cat /tmp/vserver-ui/chain/psinode.pid)

# start again, with the chain as it was
/Users/dlarimer/agents/app/vserver-ui-build/rust/rust-node-target/release/psinode-rs /tmp/vserver-ui/chain \
    --producer prod --host vsui.lvh.me --listen https://127.0.0.1:8809 --listen /tmp/vserver-ui/chain/socket \
    --tls-cert ~/.psibase-dev-ca-lvh/vsui.lvh.me.pem --tls-key ~/.psibase-dev-ca-lvh/vsui.lvh.me.key \
    >> /tmp/vserver-ui/chain/node.log 2>&1 &
```

Node admin: https://x-admin.vsui.lvh.me:8809 (one-time password in
`/tmp/vserver-ui/chain/admin-enroll-password.txt`).

## The browser test

```sh
cd /tmp/vserver-ui/e2e     # holds page.mjs, signin-lib.mjs and node_modules/playwright-core
PSIBASE_HOST=vsui.lvh.me NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca-lvh/ca.pem \
BUILD=/Users/dlarimer/agents/app/vserver-ui-build CHAIN=/tmp/vserver-ui/chain SHOTS=/tmp/vserver-ui/shots \
TREE=/Users/dlarimer/agents/app/vserver-ui node page.mjs 8809
```

Each run signs up a new account and reserves 2 MB, which raises the surge
fee again.
