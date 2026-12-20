# The Resources page: where to see it

gofractally/psibase#2445. A chain is running for this on the Rust node
(`psinode-rs`), booted 2026-12-08 from branch `claude/vserver-ui` (with `claude/vserver-disk-model` c04472e181 merged) (worktree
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
3. A new account has 13.75 psi of fuel, and a megabyte costs about 125 psi on
   this chain, more while the surge is up: on its sign-up fuel an account can
   reserve about 0.1 MB, or store some 400 small rows (0.032 psi each).
   The form starts at 1 MB. Give your account fuel from the chain's
   treasury (100,000 psi), then press "read again" at the top of the page:

   ```sh
   PSIBASE_HOST=vsui.lvh.me bash /Users/dlarimer/agents/app/vserver-ui/tools/apps-demo/fuel.sh \
       /Users/dlarimer/agents/app/vserver-ui-build /tmp/vserver-ui/chain3 <your account>
   ```

4. History: the network keeps no record of a transaction unless the
   account asks. The History panel says so and offers "Keep my history from
   now on" (it costs nothing on this chain). Press it BEFORE the next
   steps if you want them listed after a reload; without it the panel lists
   what the page has seen since it was opened, and "Your disk" shows two
   figures and no chart.
5. In "Reserve disk": type an amount in MB, read the three parts of the
   price, press "Reserve". Your positions and the history show it.
6. Store a small file in Files (or in the terminal page: Files, `u`), then
   unpin it; come back. The history has a row for each transaction, in a
   sentence: "Stored 512 B: 512 B from your reserved disk"; "Stored 512 B,
   removed 1,280 B: 512 B returned to your reserved disk. 256 B were not
   yours: shared among accounts that paid for disk".
7. "Give back" in the same panel: what it quotes is what the history then
   says you were paid.

## What you will see

- **Tiles**: the price now of CPU, network and disk, the surge fee, the
  allocation, the index.
- **Charts**: ONE BAR each. The chain is minutes old, so every chart has a
  single column, the bar still open: a dot for a price, one band for the
  allocation, one candle for the surge fee. Nothing was made up to fill
  them. 90 d draws bars of a day; 7 d bars of 2 hours, 30 d of 8 hours, 1 y
  of 4 days: each shows the one bar there is.
- **Figures that move by themselves**: your positions, your fuel and the
  history follow each transaction of yours, made on this page or anywhere
  else, and a refill by anybody: the page's views are live queries of the
  client plugin, answered again from the service's billing events. The
  tiles and the block number beside "read again" are as of the block they
  were read at: the service's event of each block's figures is not emitted
  yet (gofractally/psibase#2451), and the page asks nothing by itself; a
  press of "read again" reads them.
- **The surge fee is up**, for real: one test account reserved 500 MB at
  once, against a target growth of 2.8 GB a day averaged over a minute. It
  was about 100% of the curve's price at the last run and falls by itself
  (it halves in about an hour of quiet). The candle shows the rise from
  nothing.
- **The disk index** reads beside the spot price (125.38 against 125.45 at
  the last run).
- **The allocation**: 0% of 499.0 GB; about 403 MB reserved, 60.8 MB the
  system's, a few hundred bytes freed and waiting in the pool.
- **Not built, and saying so in their places**: the index-and-market chart,
  "Trade disk price", "Fund the pool", "Proposals", "History of changes".
  "Parameters now" is to read.

The five accounts the browser test made (`disk` and six letters each) have
reserved, stored, removed and given back disk (2 MB each, one 500 MB). The
first has its history off; the others have it on. Their passkeys were in
the test's browser and are gone, so their own pages cannot be opened: what
they did shows in the network's figures, and yours shows on your own page.

## The node

PID 26721 (also in `/tmp/vserver-ui/chain3/psinode.pid`).

```sh
# stop
kill $(cat /tmp/vserver-ui/chain3/psinode.pid)

# start again, with the chain as it was
/Users/dlarimer/agents/app/vserver-ui-build/rust/rust-node-target/release/psinode-rs /tmp/vserver-ui/chain3 \
    --producer prod --host vsui.lvh.me --listen https://127.0.0.1:8809 --listen /tmp/vserver-ui/chain3/socket \
    --tls-cert ~/.psibase-dev-ca-lvh/vsui.lvh.me.pem --tls-key ~/.psibase-dev-ca-lvh/vsui.lvh.me.key \
    >> /tmp/vserver-ui/chain3/node.log 2>&1 &
```

Node admin: https://x-admin.vsui.lvh.me:8809 (one-time password in
`/tmp/vserver-ui/chain3/admin-enroll-password.txt`).

## The browser test

```sh
cd /tmp/vserver-ui/e2e     # holds page.mjs, signin-lib.mjs and node_modules/playwright-core
PSIBASE_HOST=vsui.lvh.me NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca-lvh/ca.pem \
BUILD=/Users/dlarimer/agents/app/vserver-ui-build CHAIN=/tmp/vserver-ui/chain3 SHOTS=/tmp/vserver-ui/shots \
TREE=/Users/dlarimer/agents/app/vserver-ui node page.mjs 8809
```

Each run signs up a new account, turns its history on (`HISTORY=0`: leaves it
off) and reserves 2 MB (`RESERVE=500 GIVE_BACK=100` for a burst that raises
the surge fee).
