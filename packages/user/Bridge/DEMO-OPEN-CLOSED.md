# Two networks: send tokens from one to the other

Two networks run on this machine:

| | Address | It calls itself |
|---|---|---|
| open | https://open.localhost:8841 | open-net |
| closed | https://closed.localhost:8843 | closed-net |

Use **Chrome or Firefox**. Safari does not open names under
`.localhost` the way this needs.

Start them (once; they keep running):

```
packages/user/Bridge/live/open-closed.sh <build-dir>
```

It prints the two addresses and the process ids, and writes them to
`<build-dir>/demo/open-closed/RUNNING`. Stop a network with
`kill <pid>`.

There are three ways to send. Each ends with the tokens on the other
network.

## 1. In the browser

1. **Make an account on each network.** Open
   https://bridge.open.localhost:8841/ and press **Sign in**; make an
   account (say `alice`). Do the same at
   https://bridge.closed.localhost:8843/ (the same name, or another:
   it is the account that receives, or that finishes your own transfer
   there).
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
   - The page says **Sent**, and a few seconds later **Delivered on
     closed.localhost:8843 by** the account you are signed in as on
     closed.localhost. Nothing more to press, as long as the other
     network's window is still open and you are signed in there.
   - Each network has its own accounts. The window of closed.localhost
     says who you are there ("You are other111 on closed.localhost:8843.
     This account will deliver the transfer here."): that account, not
     your account on open.localhost, delivers the transfer and pays the
     little it costs there. The tokens go to the receiver you named,
     whoever delivers.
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

**Under the home page's dock** (https://home.open.localhost:8841/, when
the dock is on this build) the same pages run framed, and the other
network's window is opened from the dock's own bar on your press. Until
the dock is on this build, use the addresses above.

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

## 2. The terminal views, in the browser's terminal app

The bridge has a terminal view (keyboard only). In the browser it runs
in the terminal app, https://cli.open.localhost:8841/ (from the dock:
the terminal app, then `bridge`).

What it does there today:

- **Send to a network you have sent to before** (from the page, say):
  type the token, the amount and `bob@closed.localhost:8843`, press
  Enter. It sends, and says `It is on its way. Finish it on the
  bridge's page:` with the page's address. The view cannot open the
  other network's window, so the transfer is finished on the page: open
  that address and press **Finish on closed.localhost:8843** on the
  transfer's row. One press.
- **Send to a network for the first time:** it sends nothing and shows
  the bridge's page's address with the form already filled
  (`…/?to=bob%40closed.localhost%3A8843&token=PSI&amount=10`). Open it:
  the form is filled, and **Send** goes on as in the first way. The
  address is shown as text: copy it, or press it where the terminal app
  makes it pressable.
- Everything else in the view (what arrived, taking it into the
  balance, what you sent, taking back) works as in a real terminal.

## 3. In a real terminal

The terminal client `clpsi` is signed in on one network for each home
directory it keeps. To send and have it arrive, sign in on both, each
with its own home (the second is your account on closed: you need one
to receive there):

```
export CLPSI=<build-dir>/clpsi-target/release/clpsi
export CLPSI_ARGS="--cacert $HOME/.psibase-dev-ca/ca.pem"
CLPSI_HOME=~/.clpsi-open   $CLPSI $CLPSI_ARGS -a https://open.localhost:8841   login alice
CLPSI_HOME=~/.clpsi-closed $CLPSI $CLPSI_ARGS -a https://closed.localhost:8843 login alice
```

(An account made in the browser has a passkey, not a key the terminal
holds: for the terminal make an account with a key, `clpsi key
generate`, and create it with that key.)

Once, before the first send to a network, let the bridge ask that
network which network it is:

```
CLPSI_HOME=~/.clpsi-open $CLPSI $CLPSI_ARGS outside allow bridge relay.closed.localhost:8843
```

Then:

```
CLPSI_HOME_HERE=~/.clpsi-open CLPSI_HOME_THERE=~/.clpsi-closed \
    packages/user/Bridge/live/send.sh 10 PSI bob@closed.localhost:8843
```

It asks before the first send to a network ("You have not sent to
closed.localhost:8843 before. It calls itself closed-net.") and shows
the wallet's question, then prints `Sent 10 PSI to
bob@closed.localhost:8843.` and `Arrived on closed.localhost:8843.`
(about two seconds on this machine). It sends on open and then receives
the transfer on closed as your account there: no other program is
involved.

Without `CLPSI_HOME_THERE` (or signed out there) it sends, says that
this terminal is not signed in on the other network, and prints the link
with which somebody with an account there receives it.

`send.sh` is a script around `clpsi` because the terminal client knows
one network at a time. A terminal client that is signed in on several
networks at once, with `clpsi send 10 PSI to bob@closed.localhost`, is
being built; when it is here the bridge's full-screen view (`clpsi
bridge`: one **To** field, `name@network`) finishes the transfer itself
and says `Arrived`. Until then the view sends and says `It is on its
way`, and `send.sh` or the page finishes it.

## What is not done yet

- The token that arrives is shown by its number (`#3`, "wrapped #3")
  until the wallet's token names are in: then it reads
  `bridge.open.PSI` on closed and `bridge.closed.PSI` on open (the
  bridge takes the first word of what a network calls itself).
- "Confirm its name" under **More** needs a setting a browser page
  cannot ask for yet. The demo's networks have confirmed each other's
  names already.
- The demo does not run the carrier program. With `CARRIER=1` the
  start script runs it both ways: it then delivers what nobody
  finished. Nothing above needs it.
