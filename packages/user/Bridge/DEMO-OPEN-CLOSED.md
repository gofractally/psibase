# Two networks: send tokens from one to the other

Two networks run on this machine:

| | Home page | It calls itself |
|---|---|---|
| open | https://home.open.localhost:8841/ | open-net |
| closed | https://home.closed.localhost:8843/ | closed-net |

**Use Chrome.** Firefox works with the caveats listed at the end. Safari
is not supported here: it does not open names under `.localhost` the way
this needs, and nothing below was run on it.

Start them:

```
packages/user/Bridge/live/open-closed.sh <build-dir>
```

It prints the addresses and the process ids, and writes them to a file
named `RUNNING` in the directory it booted into. Stop a network with
`kill <pid>`. Started again, it never writes into a directory that
exists: see "Starting again" at the end.

There are three ways to send. Each ends with the tokens on the other
network.

## 1. In the browser, from the home page

Every network has one home page with its apps in a list on the left (the
dock). An app runs beside the list; the address bar stays on the home
page.

1. **Make an account on each network.** Open
   https://home.open.localhost:8841/ and press **Sign in**; make an
   account. A username is 8 to 10 characters (say `alicedemo`). Do the
   same at https://home.closed.localhost:8843/, with the same name or
   another (say `bobbydemo`).
   Each network has its own accounts: the one on closed receives there,
   or delivers your own transfer there.
2. **Get something to send.** In the list on open, press **Wallet**. The
   first time an app is opened the home page says that it has not been
   opened as you on this device, and one press takes you through
   "Continue as" and back. A new account is sent 100 PSI, which waits in
   the wallet: accept it.
3. **Open the Token Bridge** from the list. The first time, press **Choose
   from my tokens** under Token: the wallet's own page comes up on top, and
   **Approve** there lets the bridge list what you can send.
4. **Send.** Choose PSI, type an amount, and in **To** type
   `bobbydemo@closed.localhost:8843`. Press **Send**.
   - The first time you send to a network, the page shows its name and
     asks you to **Continue**.
   - A bar at the top of the home page says **Token Bridge wants to open
     bridge.closed.localhost:8843 in a new window**. Press **Open**.
     (A page inside the home page cannot open a window itself: the home
     page asks you, so that nothing opens unasked.)
   - The window of closed.localhost says who asks, what is asked, and
     who you are there: "You are bobbydemo on closed.localhost:8843.
     This account will deliver the transfer here." The first time it
     says **Not signed in**: press **Sign in** there, then **Continue
     as** your account on closed (or press **Answer without an
     account**). Leave the window open.
   - Back on the home page of open the wallet's page comes up on top:
     **Approve** the payment.
   - The bridge says **Sent**, and a few seconds later **Delivered on
     closed.localhost:8843 by** the account you are signed in as there.
     That account, not your account on open, delivers the transfer and
     pays the little it costs there. The tokens go to the receiver you
     named, whoever delivers.
5. **On the other network**, as the receiver, open
   https://home.closed.localhost:8843/ and the **Token Bridge**: the tokens
   are under **Arrived for you**. **Take into balance** brings the
   wallet's page up on top (twice the first time for a token you have
   not held before: to hold it, then to move it).
6. **Send some back.** Under **More**, **Tokens from other networks**,
   press **Send back**, type the amount and `alicedemo@open.localhost:8841`,
   and send as before. The original tokens are released on open.

The second send to the same network is three presses: **Send**, **Open**
in the home page's bar (if the window was closed), and the wallet's
**Approve**.

### What the tokens are called

PSI of open, once it is on closed, is `bridge.open.PSI` there: the
bridge is its issuer on closed, `open` is the first word of what the
network it came from calls itself, and `PSI` is what that network calls
the token. PSI of closed is `bridge.closed.PSI` on open. In the wallet,
the token's page has a link, "The issuer's terms for this token", which
opens the bridge's page saying which token of which network it stands
for, and who issues it there.

A token whose home network gives it no name is shown by its issuer and
number (`bridge.#5`) until it has one. If two tokens of one network have
the same name, the second to arrive keeps its number, and the bridge's
page about it says so.

### A token and a symbol of your own, and the exchange

All three are in the home page's list. Whatever needs your tokens, or
needs to see them, brings the wallet's own page up on top, as the bridge
does.

- **A token of your own.** In the **Wallet**, **Issue**, **Create a
  token**: give it a name (1 to 6 letters and digits, say `GOLD`; it
  cannot be changed later) and press **Create token**. It is listed as
  `<your account>.GOLD`.
- **Symbols.** Under **Get a symbol** type a name and press **Check**:
  the page says whether it is available and what it costs (5 PSI here).
  Choose **Put it on one of my tokens** and press **Choose from my
  tokens** (the wallet asks once whether Symbols may see your tokens),
  pick your token, then press **Buy … for 5 PSI** and approve on the
  wallet's page. It answers "… is yours. `<your account>.GOLD` is now
  called …". Or choose **Keep it for later**: it is then under **Your
  symbols**, with **Put on a token**.
- **Exchange.** A new network has no market ("Nobody has made a market
  here yet"). On the right, the ticket has four tabs: **Spot**,
  **Margin**, **Deposit**, **Withdraw**. Under **Deposit** press **Show
  the tokens in my wallet** (the wallet asks once), choose PSI, type an
  amount and press **Deposit**; approve on the wallet's page. It answers
  "Deposit: applied in block …" and the amount is your trading balance.
  A trade needs a market: **+ Create market**, with two tokens.

### What to know

- The same pages work without the home page, each at its own address
  (https://bridge.open.localhost:8841/,
  https://tokens.open.localhost:8841/). There the bridge opens the other
  network's window itself, and the wallet's question takes you to the
  wallet's page and back.
- If you close the other network's window before a transfer arrived, the
  transfer's row under **Sent** has a button, **Finish on
  closed.localhost:8843**.
- If you have no account on the other network, the transfer is sent all
  the same and arrives when somebody with an account there opens its
  link (under **Details**).
- A transfer that does not arrive within the days you gave it (7 unless
  you change it) can be cancelled on the other network and then taken
  back here.
- In the wallet's **Activity** on the receiving network a transfer is
  one entry, "bridge now holds 10.0000 for you · from open-net", and
  once you took it, "Taken into your balance from bridge · received
  from open-net".
- You can also start in the **Wallet**: in its **Send** form type
  `bobbydemo@closed.localhost:8843` in **To**. It says that the account
  is on another network and that the bridge takes it there; **Continue**
  opens the Token Bridge with the form filled.

## 2. The terminal views, in the browser's Terminal app

Every app has a text screen (keyboard only). In the browser they run in
the **Terminal** app, in the home page's list. It opens on a list of
your apps, each with a line of what you have there (the Wallet's line is
your PSI balance). An app's number, or the arrow keys and Enter, opens
its screen: the Token Bridge is in the list. Esc goes back.

What the bridge's screen does there today:

- **Send to a network you have sent to before** (from the page, say):
  type the token, the amount and `bobbydemo@closed.localhost:8843`, press
  Enter. It sends, and says `It is on its way. Finish it on the
  bridge's page:` with the page's address. A text screen cannot open the
  other network's window, so the transfer is finished on the page: open
  the Token Bridge and press **Finish on closed.localhost:8843** on the
  transfer's row. One press.
- **Send to a network for the first time:** it sends nothing and shows
  the bridge's page's address with the form already filled
  (`…/?to=bobbydemo%40closed.localhost%3A8843&token=PSI&amount=10`). Open it:
  the form is filled, and **Send** goes on as in the first way. The
  address is shown as text: copy it.
- A send that needs the wallet's approval is told so on the text screen
  and is not shown the approval there: send from the Token Bridge's page instead.
- Everything else on the screen (what arrived, taking it into the
  balance, what you sent, taking back) works as in a real terminal.

## 3. In a real terminal

The terminal client is `clpsi`. One home directory has one network of
its own (the one `clpsi login` signed in on first: open, here) and may be
signed in on others beside it. A network is named as it stands after the
`@`: `closed.localhost:8843`.

```
clpsi key import <file> --name bobby-closed
clpsi login bobbydemo --network closed.localhost:8843 --key bobby-closed
clpsi send 10 PSI to bobbydemo@closed.localhost:8843
```

The first line it prints is always where from, where to and what, before
anything is signed:

```
From alicedemo on open.localhost:8841 to bobbydemo on closed.localhost:8843: 10 PSI
```

It asks once, sends on open, then receives the transfer on closed as
your own account there, in the same run, and ends `Arrived on
closed.localhost:8843.` No other program is involved. If nobody is
signed in on the other network it is sent all the same, says so, and
prints the link somebody with an account there opens.

The other way: `clpsi send 10 PSI to alicedemo@open.localhost:8841
--from bobbydemo@closed.localhost:8843`. `clpsi whoami` lists every network you are
signed in on.

The bridge's full-screen view (`clpsi bridge`: one **To** field,
`name@network`) does the same after its own send and says where it
arrived.

(An account made in the browser has a passkey, not a key the terminal
holds: for the terminal make an account with a key, `clpsi key
generate`, and create it with that key.)

Fallback, for a build whose `clpsi` has no `send`: two home directories
and a script, `CLPSI_HOME_HERE=~/.clpsi-open
CLPSI_HOME_THERE=~/.clpsi-closed packages/user/Bridge/live/send.sh 10
PSI bobbydemo@closed.localhost:8843`.

## What is not done yet

In the order a person meets it.

On the home page (the dock):

- The first time each app is opened, the home page says "<App> has not
  been opened as <you> on this device yet", and one press takes you
  through "Continue as" and back. Once per app, per account, per
  browser.
- An app shows a coloured letter in the list until it was opened once in
  this browser; some apps always do.
- The other network's window opens as a separate browser window, after
  the home page's own question each time.
- The answer after a payment reads "paid" with no transaction number.
- An app in the list cannot be closed.
- A text screen in the Terminal that needs the wallet's approval is told
  so and is not shown the approval there.

In the bridge:

- "Confirm its name" under **More** needs a setting a browser page
  cannot ask for yet. The demo's networks have confirmed each other's
  names already.
- A network is written with its port (`closed.localhost:8843`) wherever
  it is named, because that is its address on this machine.
- Sending from the Terminal app's text screen is finished on the
  Token Bridge's page (see the second way).
- The demo does not run the carrier program. With `CARRIER=1` the start
  script runs it both ways: it then delivers what nobody finished.
  Nothing above needs it.

In Firefox:

- The home page shows "Welcome" and Sign in although you are signed in
  to the network: press Sign in once.
- The other network's window could send the home page's tab to another
  address. Whatever that window says is advice: what happened is read
  from the network itself.

Safari and phones: not run.

## Starting again

`open-closed.sh` never writes into a directory that exists. If a pair it
booted earlier is running on the two ports, it stops that pair by its
process ids, leaves its directory as it is on disk (the accounts and
transfers made on it stay there), and boots the new pair into a new
directory beside it (`open-closed-2`, `open-closed-3`, …). At the end it
prints the command that brings the old pair back:

```
kill <the new pair's two pids>
packages/user/Bridge/live/open-closed.sh <build-dir> --resume <the old directory>
```

`--resume` boots nothing: it starts the two nodes on the files that are
there. It uses the node program of the build as it is now, which may be
newer than the one those files were written with.
