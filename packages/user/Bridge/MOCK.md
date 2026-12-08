# The bridge page: layout to look at before it is built

gofractally/psibase#2449; bridge.md "The user interface". Not built. Each
chain serves its own page at `bridge.<its domain>`; a page signs only on
the chain that serves it and reads the other chain's public queries.

Words used: **locked**, **wrapped**, **on its way**, **waiting for you**,
**receive**. No "lock/mint/burn/release" on the page.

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
|  Proof kept for [ 7 ] days                  costs 0.0021 PSI |
|                                                              |
|  10.00 CFE will be locked here. bob receives 10.00 wrapped   |
|  CFE on Chain B, which can be sent back at any time.         |
|                                                              |
|                                   [ Send 10.00 CFE ]         |
+--------------------------------------------------------------+
```

- The chain list is the chains this chain's producers have endorsed a
  channel for. A chain with none is not offered.
- "found on Chain B" is read from Chain B. If the account is not found
  there, the button is off and the page says: "There is no account bob on
  Chain B. A transfer to it could not be received."
- A token that cannot be sent is listed greyed, with why: "its issuer can
  still take it back" or "its issuer can still cancel it".
- A wrapped token offers only its home chain.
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
|  Sent. It arrives when somebody carries it.                  |
|  https://bridge.chainb.example/receive?from=<chain>&n=42     |
|                                    [ Copy link ] [ Open ]    |
+--------------------------------------------------------------+
```

- This chain knows that it sent the transfer, and no more: whether it was
  received is the other chain's to say, which a page cannot ask.
- The link is shown from the start.

## Step 3 and 4, receiving chain: Received, and waiting for you

```
+--------------------------------------------------------------+
|  Bridge                                      bob  [account]  |
+--------------------------------------------------------------+
|  Received, not yet in your balance                           |
|   2.00 wrapped CFE                    [ Take into balance ]  |
|                                                              |
|  Waiting for you: delivered                                  |
|   10.00 wrapped CFE from Chain A   number 42    [ Receive ]  |
|                                                              |
|  Held                                                        |
|    4.00 CFE from Chain B   number 7                          |
|    the token's issuer has frozen it           [ Try again ]  |
|                                                              |
|  Waiting for you: not delivered here yet                     |
|   from Chain A   number 43          Not received here yet.   |
+--------------------------------------------------------------+
```

A page does not carry a transfer yet, because its proof is on the other
chain, which a page cannot ask; the carrier program carries it. What it
delivered waits in the relay app's inbox and shows under "Waiting for
you: delivered"; what the bridge then received shows under "Received, not
yet in your balance".

The three lists, in order, and then the links:

- **Received, not yet in your balance**: what the bridge holds for the
  signed-in account, as this chain's own query says it. "Take into
  balance" is one transaction: accept the token, and out of the deposit
  into the balance.
- **Waiting for you: delivered**: the transfers delivered to this chain
  that wait in the relay app's inbox and whose receiver is the signed-in
  account, each with its amount, its token and the chain it is from (it
  is on this chain, so these are known). "Receive" is one press: the
  bridge's `receive`, and out of the deposit into the balance, in one
  transaction. Where the token has never arrived on this chain the same
  press is two transactions (the receive makes the wrapped token), which
  the page does not say; if the second does not go through, the amount is
  under "Received, not yet in your balance". If the bridge's inbox on
  that channel is full, the page first has the bridge receive what else
  waits there (at most 8 a transaction) and says in one line how many.
  What the bridge made of the press, if it did not simply receive, is
  said in its reason's words (held, dropped, sent back).
- **Held**: the transfers for the signed-in account that the bridge took
  and could not apply yet, each with why in plain words. "Try again" is
  one transaction: the bridge's `apply`.
- **Waiting for you: not delivered here yet**: a transfer the person was
  given (opened with its link, or entered), shown with what they
  entered, the sending chain and the number, and whether it was received
  here: nothing of its amount, its token or its receiver, which are in a
  message on the other chain. Choosing one shows the relay app's own
  sentence, with the carrier program's command to copy.
- The list of transfers waiting for an account that are not yet
  delivered is asked of the sending chain (open: BR-O4, it needs an index
  there).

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

- Whether steps 3 and 4 are one screen (as drawn) or two.
- Whether the page offers the days, or always uses one number.
- The terminal view has four screens: received and waiting (the first,
  and the one it opens on when something arrived), send, on its way,
  wrapped and locked.

## Not built

- The check that the receiver exists on the other chain ("found on
  Chain B"): this chain cannot see the other's accounts. (A transfer to
  an account that does not exist is sent back to its sender by the
  bridge there.)
- What is locked here beyond the chains this device sent to: the bridge
  lists no vaults.
- Carrying from a page: the relay app's plugin cannot reach the other
  chain, so no press delivers. The carrier program delivers.
- LISTING WHAT WAS DELIVERED, on a real page: the list "Waiting for you:
  delivered" is the relay app's inbox, which only the relay app's own
  plugin can ask for, and its plugin today has no call for it (the
  bridge's plugin needs `inboxes()` of it; the bridge's service cannot
  read relay's rows either). Until it has, that list says it cannot be
  shown, and a delivered transfer is received by its chain and number
  (the bridge's `receive` alone; what arrived then shows under "Received,
  not yet in your balance").
- The page itself. The terminal view shows these screens.

## The first live run's chains

The two demo chains of the first live run have the LANDED bridge: relay
calls it, and it burns a wrapped token sent home, which uses the wrapped
token's issuance up for good (gofractally/psibase#2457). The screens
above, and `live/demo.sh`, are for chains with the inbox relay and the
bridge that receives from it and keeps a pool.
