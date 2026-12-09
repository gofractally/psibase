# The bridge's page: the flow being built

gofractally/psibase#2449. The owner's approved flow (2026-12-08), which
supersedes the earlier drafts of this note (no frame of the other
chain, no `/embed`, no relay post page). It is flow E of the design
book (`doc/src/psibase/app-flows.md`), built from flow A (asking the
wallet), flow D (a page of one network works with a window of another)
and flow C (a proof attached by relay's plugin). The skill's "Asking
another app for something" and "Who navigates" govern each step.

## The owner's words

> sender@bridge.fromchain
> - has permission to see tokens/balances
> - fills out how much he wants to send to receiver@provider.otherchain
> - redirect new window to sender@bridge.otherchain#can sender@otherchain
>   send PSI.fromchain to receiver? logs sender in if needed, makes sure
>   the bridge takes PSI from fromchain and that receiver is a valid
>   account authorized to take proxyPSI
> - passes message to creator window or back to
>   bridge.fromchain#confirmation message
> - authenticates confirmation message and then does first transaction
>   sending PSI to local bridge, and generating merkle event
> - waits for viable cross-chain proof of merkle..
> - opens tab to post proof to otherchain... Button: "Post Receipt?" ->
>   sign transaction to prove and notify bridge and receiver.

> receiving chain may have various custom policies, the token may black
> list the receiver... point is the receiver chain can do any prechecks
> it wants

Also his: "sender must select a 'from: ' [drop down with their sub
accounts / beneficiary accounts they can claim from]".

## The two pages

**The sending page**, `bridge.<network A>/` (the page that exists):
balances by the wallet's grant; the form (from, token, amount,
`receiver@provider`, days); the confirmation of where it goes; the
payment through the wallet; the list of what was sent and not yet
carried, and of what expired.

**The check window**, `bridge.<network B>/check.html`: a small document
of its own, made only for this exchange, that keeps its tie to the
window that opened it. It shows what is asked and by which site, signs
the person in on B if need be, answers yes or no, and later shows one
button, "Post receipt?".

## Steps

| # | What happens | Built on |
|---|---|---|
| 1 | The sending page has the wallet's grant to read balances and lists the tokens | Built (flow A) |
| 2 | The person fills in the amount and `receiver@provider` and presses Send | Form built; `receiver@provider` new |
| 3 | The page shows WHERE THIS GOES: the provider's host, large; the name proven for that chain's channel if this chain holds one; a plain warning if this device has not sent to that provider before; providers used before are offered instead of typing. One button: "Check with <provider>" | New |
| 4 | The press opens `https://bridge.<provider>/check.html` in a window. The page sends it the question by window message, to that origin only: this body (token, amount, receiver, sender), from this chain | New |
| 5 | The window shows which site asks and what; signs the person in on B if need be; asks B's own bridge what `receive` would do with exactly that body (`judged`: whatever B checks); if not, says why in B's words, in the window. A site not used before is answered only on a press. It answers its opener yes or no, to the origin that asked, and names its chain | New page; `judged` exists |
| 6 | The sending page takes an answer only from the origin it opened. Yes is advice. It sends: one transaction, the wallet's transfer asked through `request_payment` and added with the wallet's approval, and `bridge.send` | Built to the wallet's question; the signed shared transaction is on head |
| 7 | The page waits until relay says the transfer can be proven | Relay's plugin as it is |
| 8 | The page hands the window the transfer (chain, number, body) by message. If the window was closed, "Post receipt" on the transfer's row opens it again, on a press | New |
| 9 | The window shows "Post receipt?". On the press it submits one transaction on B: `bridge.receive`, relay's plugin attaching the proof | `receive` built; the button new |
| 10 | The window tells its opener it was posted (advice). The receiver's wallet on B shows the bridge holds funds for them; the receiver claims there | Wallet |

## Window messages

All are objects `{ bridge: 1, type, id, … }`. Each side accepts a
message only from the other's exact origin, and posts only to it.

| From | Type | Carries |
|---|---|---|
| Sending page | `ask` | `fromChain`, `body` (hex): the transfer as it would be sent. Repeated until heard |
| Window | `heard` | nothing: the question arrived |
| Window | `answer` | `ok`: yes or no; `chain`: the window's own chain id. No reason: the reason is shown in the window |
| Sending page | `post` | `fromChain`, `seq`, `body` |
| Window | `posted` | `ok` |

What the sending page believes: nothing that matters. The chain named
in an answer is used only if this chain's producers have endorsed a
channel for it (the bridge sends to no other).

## What stays as a stated limit

- In a browser, relay's plugin on B fetches the proof from chain A's
  provider through the outside call, and a page cannot yet ask the
  person to allow those two hosts. The window sets the provider from
  the origin that opened it and says what to allow.
- The wait of step 7 is the range checkpoint's until relay's proof by
  the message's own block lands.
- "From": the main balance only, until the wallet answers where a
  token can be paid from (`../Tokens/APP-REQUESTS.md`).
- Under the home dock, home opens the windows. Not designed here.

## Order of building

1. The check window, the window messages, the confirmation step, the
   resumable list; unit tests; an e2e between two chains that asserts
   on what the two pages show.
2. The wallet's read of where a token can be paid from, and the "From"
   choice.
