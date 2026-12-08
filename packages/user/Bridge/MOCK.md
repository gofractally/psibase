# The bridge page: layout to look at before it is built

gofractally/psibase#2449; bridge.md "The user interface". Not built. Each
chain serves its own page at `bridge.<its domain>`; a page signs only on
the chain that serves it.

Words used: **locked**, **wrapped**, **on its way**, **waiting for you**,
**receive**, **expired**, **voided**, **take back**, **the link**. No
"lock/mint/burn/release", no "record", "body", "hash" or "proof" on the
page, except where a refusal has to say what is missing.

## What a person has to know: the link

A transfer is received with ITS LINK, and taken back with it if it is
never received. The chains keep only a fingerprint of what the transfer
says (the token, the amount, the receiver, the sender); the link carries
the rest.

- The sender is shown the link the moment the transfer is sent, and
  hands it to the receiver (or to anyone: whoever opens it can complete
  the transfer, to the receiver named in it and to nobody else).
- The sender's device keeps it too. From that device the transfer can be
  taken back without the link.
- The sending chain's history has it as well, for as long as a node
  keeps history: a node may prune it. History is kept at least as long
  as a transfer can still need it: the days it can be received, the 7
  days in which it can be voided, and the 22 days its notice lives. That
  is a setting of the node, not a rule of the chain.

**If the link is lost** and the sender's device is gone and the node has
pruned its history: the transfer can be neither received nor taken back,
and the amount stays locked for good. Who can recover it then: only
somebody who can write out exactly what the transfer said (the token, the
amount, the receiver, the sender): the page offers this to the sender
under "On its way" ("Rebuild from what I sent"), since the sender knows
all four.

## Step 1, sending chain: Send

```
+--------------------------------------------------------------+
|  Bridge                                    alice  [account]  |
+--------------------------------------------------------------+
|  Send to another chain                                       |
|                                                              |
|  Token        [ CFE  Coffee            v ]   you have 120.00 |
|  Amount       [ 10.00                    ]                   |
|  To chain     [ Chain B (chainb.example) v ]                 |
|  To account   [ bob                      ]  found on Chain B |
|                                                              |
|  Can be received for [ 7 ] days                              |
|                                                              |
|  10.00 CFE will be locked here. bob receives 10.00 wrapped   |
|  CFE on Chain B, which can be sent back at any time. If it   |
|  is not received in 7 days you can take it back.             |
|                                                              |
|                                   [ Send 10.00 CFE ]         |
+--------------------------------------------------------------+
```

- The chain list is the chains this chain's producers have endorsed a
  channel for. A chain with none is not offered.
- **The other chain must listen for this one.** Before the button is on,
  the page asks Chain B whether its producers have endorsed a channel
  for this chain. If not: "Chain B does not accept transfers from this
  chain yet. A transfer sent now could be neither received nor taken
  back." and the button is off. (Not built: it needs the outside-host
  call. Until it is, this is the one way to lose a transfer that the
  service cannot prevent.)
- "found on Chain B" is read from Chain B. If the account is not found
  there the page says: "There is no account bob on Chain B. A transfer to
  it cannot be received until there is; after 7 days you can take it
  back."
- A token that cannot be sent is listed greyed, with why: "its issuer can
  still take it back" or "its issuer can still cancel it".
- A wrapped token offers only its home chain.
- Days: 1 to 22.
- The button is one transaction: into the deposit, and `send`. For a
  token never sent before it also opens the token to deposits.

## Step 2, sending chain: On its way

```
+--------------------------------------------------------------+
|  10.00 CFE to bob on Chain B                                 |
|                                                              |
|  (1) Locked here                                    done     |
|  (2) Received on Chain B                  not known here     |
|                                                              |
|  Sent. It arrives when somebody receives it there with this  |
|  link, in the next 7 days. Keep the link: without it the     |
|  transfer can be neither received nor taken back.            |
|  https://bridge.chainb.example/receive?from=…&n=42&body=…    |
|                                    [ Copy link ] [ Open ]    |
+--------------------------------------------------------------+
```

When it was not received in time and was voided on Chain B, and this
chain has been told:

```
|  (1) Locked here                                    done     |
|  (2) Received on Chain B            not received in time     |
|                                                              |
|  It was not received in time.          [ Take back 10.00 ]   |
```

- "Take back" is one transaction: the bridge's `refund` and out of the
  deposit into the balance. After it: "You took it back."
- This chain learns of the void by a notice that somebody carries home
  (the carrier program does; a page can, by the notice's number).
  Until then the transfer shows as sent.
- Where this device does not have the transfer's link: "This device does
  not have what it needs to take it back. Open the link, or rebuild it
  from what you sent."

## Step 3 and 4, receiving chain: Received, and waiting for you

```
+--------------------------------------------------------------+
|  Bridge                                      bob  [account]  |
+--------------------------------------------------------------+
|  Received, not yet in your balance                           |
|   2.00 wrapped CFE                    [ Take into balance ]  |
|                                                              |
|  Waiting for you                                             |
|   10.00 wrapped CFE for bob   from Chain A   number 42       |
|   Ready.                                        [ Receive ]  |
|                                                              |
|    4.00 wrapped TEA for bob   from Chain A   number 40       |
|   Expired, not received.                           [ Void ]  |
|                                                              |
|                                           [ Open a link ]    |
+--------------------------------------------------------------+
```

- **Received, not yet in your balance**: what the bridge holds for the
  signed-in account, as this chain's own query says it. "Take into
  balance" is one transaction.
- **Waiting for you**: the transfers the person opened by their links,
  each with what its link says (amount, token, receiver) and how far the
  relay app says it is: not yet provable, ready, received, expired,
  voided, or past voiding.
- **Receive is one press and two transactions**, which the page does not
  say: first the bridge's `receive` with the transfer's proof, which the
  relay app fetches from the sending chain; then, for one's own, the
  token into the balance. They are never one transaction: a proof goes
  only with this app's own actions. If the second does not go through,
  the amount is under "Received, not yet in your balance".
- The page needs to know where the sending chain is reached (its
  "provider": the address of a network that runs it). The person enters
  it once, on the bridge's own page, and allows two of its hosts. Where
  none is entered, or the transfer was sent only a moment ago, the press
  says so.
- Before anything is signed the page says so if the link is not this
  transfer's ("the link may be of another transfer"), or if the bridge
  would refuse it, with why.
- **Void** is offered on a transfer that expired: the relay app's own
  transaction, by anybody. Then: "Voided. Chain A is sent a notice, and
  the sender takes the transfer back there."
- A link opened with nobody signed in is shown, not kept.
- Which transfers wait for an account, without a link, is asked of the
  sending chain (open: BR-O4, it needs an index there).

## Everywhere

```
|  Your tokens from other chains                               |
|   12.00 wrapped CFE   home: Chain A, token 7   [ Send back ] |
|                                                              |
|  Locked here for other chains                                |
|   CFE   Chain B  1,240.00                                    |
```

- A wrapped token is named "wrapped <symbol>" with its home chain beside
  it (open: BR-O3).

## Open for the owner

- A transfer to a chain that has not endorsed a channel back can be
  neither received nor voided: see "The other chain must listen" above.
- Whether steps 3 and 4 are one screen (as drawn) or two.
- Whether the page offers the days, or always uses one number.
- Whether a link should be something shorter that the receiving page
  resolves on the sending chain (it then depends on that chain's
  history; the link as built does not).
- The terminal view has four screens: received and waiting (the first,
  and the one it opens on when something arrived), send, on its way,
  wrapped and locked.

## Not built

- The check that the other chain listens for this one, and the check
  that the receiver exists there: both need the page to ask the other
  chain.
- "Rebuild from what I sent": the plugin keeps the link on the device and
  reads it from history; it does not yet rebuild one from the four facts.
- Carrying a notice home from a page without knowing its number: the
  carrier program does it (`--void` voids and carries the notice).
- What is locked here beyond the chains this device sent to: the bridge
  lists no vaults.
- The page itself. The terminal view shows these screens.

## The first live run's chains

The two demo chains of the first live run have the LANDED bridge: relay
calls it, and it burns a wrapped token sent home, which uses the wrapped
token's issuance up for good (gofractally/psibase#2457). The screens
above, and `live/demo.sh`, are for chains with the relay that proves a
hash and the bridge that checks the body and keeps a pool.
