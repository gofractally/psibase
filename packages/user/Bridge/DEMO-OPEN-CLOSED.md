# Two networks: send tokens from one to the other

Two networks run on this machine:

| | Address | It calls itself |
|---|---|---|
| open | https://open.localhost:8841 | open |
| closed | https://closed.localhost:8843 | closed |

Use **Chrome or Firefox**. Safari does not open names under
`.localhost` the way this needs.

Start them (once; they keep running):

```
packages/user/Bridge/live/open-closed.sh <build-dir>
```

It prints the two addresses and the process ids, and writes them to
`<build-dir>/demo/open-closed/RUNNING`. Stop a network with
`kill <pid>`.

## In the browser (five minutes)

1. **Make an account on each network.** Open
   https://bridge.open.localhost:8841/ and press **Sign in**; make an
   account (say `alice`). Do the same at
   https://bridge.closed.localhost:8843/ (say `bob`; it can be the same
   person or another).
2. **Get something to send.** A new account is sent 100 PSI, which
   waits in the wallet: open https://tokens.open.localhost:8841/ and
   accept it.
3. **Send.** On https://bridge.open.localhost:8841/ choose PSI, type an
   amount, and in **To** type `bob@closed.localhost:8843`. Press
   **Send**.
   - The first time you send to a network, the page shows its name and
     asks you to **Continue**. A window of closed.localhost opens: sign
     in there if you have an account on it (or press **Answer without
     an account**), and press **Answer it**. Back on the first page,
     press **Send**.
   - Your wallet asks you to approve the payment. Approve; you are
     brought back.
   - The page says **Sent**, and a few seconds later **Arrived on
     closed.localhost:8843**. Nothing more to press, as long as the
     other network's window is still open and you are signed in there.
4. **On the other network** open
   https://bridge.closed.localhost:8843/ as the receiver: the tokens
   are under **Arrived for you**. **Take into balance** asks the wallet
   twice the first time (to hold this token, then to move it) and once
   after that.
5. **Send some back.** Under **More**, **Tokens from other networks**,
   press **Send back**, type the amount and `alice@open.localhost:8841`,
   and send as before. The original tokens are released on open.

The second send to the same network is two presses: **Send**, and the
wallet's **Approve**.

### What to know

- A token that came from another network is the bridge's token on this
  one. In the wallet, its page has a link, "The issuer's terms for this
  token", which opens the bridge's page saying which token of which
  network it stands for.
- If you close the other network's window before a transfer arrived, the
  transfer's row under **Sent** has a button, **Finish on
  closed.localhost:8843**.
- If you have no account on the other network, the transfer is sent all
  the same and arrives when somebody with an account there opens its
  link (under **Details**).
- A transfer that does not arrive within the days you gave it (7 unless
  you change it) can be cancelled on the other network and then taken
  back here.

## In the terminal

The terminal client is signed in on one network for each home directory
it keeps. To send and have it arrive, sign in on both, each with its own
home:

```
export CLPSI=<build-dir>/clpsi-target/release/clpsi
export CLPSI_ARGS="--cacert $HOME/.psibase-dev-ca/ca.pem"
CLPSI_HOME=~/.clpsi-open   $CLPSI $CLPSI_ARGS -a https://open.localhost:8841   login alice
CLPSI_HOME=~/.clpsi-closed $CLPSI $CLPSI_ARGS -a https://closed.localhost:8843 login alice
```

(The second is your account on closed; it needs one to receive there.)
Then:

```
CLPSI_HOME_HERE=~/.clpsi-open CLPSI_HOME_THERE=~/.clpsi-closed \
    packages/user/Bridge/live/send.sh 10 PSI bob@closed.localhost:8843
```

It asks before the first send to a network and when the wallet asks,
then prints `Sent 10 PSI to bob@closed.localhost:8843.` and `Arrived on
closed.localhost:8843.` It sends on open and then receives the transfer
on closed as your account there: no other program is involved.

Without `CLPSI_HOME_THERE` (or signed out there) it sends, says that
this terminal is not signed in on the other network, and prints the link
with which somebody with an account there receives it.

The bridge's full-screen terminal view (`clpsi bridge`) has the same
form: one **To** field, `name@network`. It sends; receiving on the other
network from inside the view is not possible yet (one view, one
network), so it then shows the transfer as on its way, and `send.sh` or
the browser finishes it.

## What is not done yet

- The token that arrives is shown by its number (`#3`, "wrapped #3")
  until the wallet's token names are in: then it reads
  `bridge.open.PSI` on closed and `bridge.closed.PSI` on open.
- The pages run on their own addresses here. Under the home page's dock
  they are framed; that is being built.
- "Confirm its name" under **More** needs a setting a browser page
  cannot ask for yet. The demo's networks have confirmed each other's
  names already.
