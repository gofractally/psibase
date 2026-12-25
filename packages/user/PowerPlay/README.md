# PoWer Play

Proof-of-work mining in WebAssembly, on a slot machine page: people
make tries in their browser and share a pot of the network's token
every seven minutes. One app in the store (the account `pwp`, shown as
PoWer Play, category games; this package is `PowerPlay`).

What it is for, in the owner's words: wasm mining to "secure the network
and incentivise faster wasm compilers and runtimes". What the code does
toward that: the pot goes to work, and the work is running a wasm
program, so whoever runs wasm faster makes more tries and finds more.
Nothing here takes part in producing blocks.

The node has no part in it that it does not have in every transaction.
A round's work is an ordinary wasm program, made on the chain and
installed as ordinary code; a win is checked by an ordinary `call` in
the sender's own paid transaction (gofractally/psibase#3116 says why
not a host function).

## The parts

| Folder | What it is |
|---|---|
| `core` | The rules, with no chain access: windows, the ticket, a try's two hashes, a win and its weight, the next difficulty, a share of a pot. The UI events (`PowerPlayUi`) |
| `generator` | The round's program, made from the round's seed: `generate` emits the wasm, `reference` says the same sum line by line in Rust |
| `service` | `pwp`: opens rounds, installs their programs, checks wins, credits and pays |
| `query-service` | `pwp+1`: compiled queries and the site |
| `client-plugin` | The store of the page (contract 2): one live query, three intents |
| `miner` | The page's `/miner.wasm`: makes a round's program in the browser and runs tries with no JavaScript between a try's hashes and the program |
| `ui` | The page: a view of the plugin |
| `listing` | What the store shows: `profile.json`, the description, the icon, the banner, the terms |

Each source file's head says its part in full. In short:

## A round

A round is a window of 420 seconds of chain time. Whoever wants to mine
in a window nobody has opened sends `open`. The service makes the
round's seed (from the chain's id, the window, the newest block when
the round is opened, which nobody had before the window began, and the
smallest digest of the round opened before it), makes the round's program
from the seed, and installs it as the code of one of its own numbered
sub-accounts: 2 for an even window, 3 for an odd one. A round takes wins
through the window after its own, so two programs are installed at any
time, and opening a round replaces the program of two rounds before.

The program is a pure function of 64 bits, different in every round. It
imports `env.setRetval` and nothing else, keeps nothing between calls,
and takes the same time whatever it is given. It is 19 to 33 KiB.

## A try, a win, a share

```text
ticket = seed (32) | difficulty (1) | account (8, little-endian)
input  = the last 8 bytes of sha256("powerplay/share-input/v1\0" | ticket | nonce)
(low, high) = the round's program (input)
digest = sha256("powerplay/share-final/v1\0" | ticket | nonce | low | high)
```

A try wins if its digest is below `2^(256 - difficulty)`. Its weight is
10,000 at that line, doubles as the digest halves, and is at most
10,000,000. `submit(window, nonces)` takes 1 to 16 nonces, ascending and
above every nonce of the account that the round took before; the service
calls the round's program once for all of them, after comparing the
installed code's hash with the round's, and refuses the whole
transaction if any is not a win.

The difficulty of a round is set from the round before it, toward 28
wins a window (one every 15 seconds), by at most 3 bits a round, and is
never easier than the service's LEAST: what mining was started at, which
`setLeast` (the service's own account) changes. The install script
starts at 14, one try in 16,384, where one ordinary browser spinning
without a pause wins about once in 15 seconds: however few are mining,
a win is an occasional find and not every spin's. (With no least a
quiet network sank to one try in 16, and every spin won a full batch.)

A round's pot is fixed when it opens. When the round takes no more
wins, `credit(window, account)` adds the account's share (the pot by its
weight over all the weight) to the one amount kept for the account, and
`claim` pays that amount in one transfer. `collect()` does both for its
sender: it credits every round of theirs that is closed at the time of
the block (eight at a time) and pays what is earned. Each payment is
added to all the account was ever paid of that token, which the page
shows as its lifetime earnings. The service pays from its own balance
and mints nothing: whoever funds mining fills it. A share is credited
only where the balance covers it on top of all that is earned and not
yet claimed; one it does not cover waits until it does. `collect()`
stops crediting at the first round of the sender's that is not covered:
the rounds before it are paid, and that round and the ones after wait
for the next `collect`. One uncovered round never keeps back the rest.

## Time

When a round closes is the chain's to judge, at a block's time. Nothing
runs on the chain at that moment, so no event says it, and a plugin is
not told a block's time (issue #3158 asks the host for that). So:

- **Collect asks the chain.** It can be pressed whenever a share is
  held; `collect()` pays what has closed by the block's time. Pressed too
  early it is refused in words and nothing is taken. The page shows the
  chain's own figure for when each round closes, as a time of day.
- **The chain's own word, where there is one.** When anybody opens a
  later round, the `Round` event means a block of that window has been,
  and the plugin marks the person's rounds two or more windows older as
  closed (`Stake.closed`). No clock is read for it.
- **The newest rounds come from the chain too**: the plugin's `latest`
  follows the `Round` events. The page names no window.
- **The device's clock is read for one thing: when a miner acts.** Which
  round a spin is made in, and sending what it found before the round
  closes. A miner has to act before a deadline and nothing can tell it
  that time has passed. The chain judges every `open` and `submit` again
  at its own block's time; nothing the page shows as fact comes from the
  device's clock, and the page has no timer that wakes it to look.
- **The device's clock never erases a proof.** Proofs that wait to be
  sent stop waiting only when the chain has taken them, when the chain
  has said their round takes no more (it refused them as too late, or
  it opened a round two windows later), or when the person discards
  them (`ui/src/lib/waiting.ts`, which reads no clock). A device whose
  clock is ten minutes fast sends late as it thinks it is, and the chain
  judges. What such a device does lose is the chance to mine: it sees
  no round as open, spins locally, and finds nothing to send.
- **A send that was not answered waits for the person.** No answer may
  mean the transaction reached the chain all the same, so the page does
  not send those proofs again by itself. They wait, with the reason on
  the face, the time until their round closes, and two buttons: "Send
  again" and "Discard". Until one is pressed nothing more is sent:
  the machine still spins, locally, and what such a spin finds is not
  a proof to send. The wait ends by itself only on the chain's word:
  it shows it holds them already, or it has opened a round two windows
  later.
- **Known limit: a refusal on a fork that is later undone.** The page
  takes "no such round" and "the round takes no more wins" as the
  chain's last word and lets the proofs go. A node that answered so
  from a block that was later replaced (one where the round had not
  been opened) can so drop proofs that the lasting chain would have
  taken. It needs a fork across the block that opened the round, and
  costs the proofs of one send (16 at most).

## What is stored, and what is told

One row of state; a row a round until it is paid; a row an account in a
round until credited; a row an account with something earned; and one
row that stays, an account and token it was ever paid in: all it was
paid (its lifetime earnings are a figure in state, not a history). No
history events. The UI events: `Round` and `Total` to everybody, `Held`,
`Earned` and `Paid` to the account, `Pot` and `Gone`.

The query service answers `state` and `rounds(windows)` to anybody, and
`held`, `stakes(account, windows)`, `earned(account)` and
`paid(account)` to the account itself only.

## The page

The plugin answers one schema (`client-plugin/api/schema.graphql`):
`state`, `latest`, `rounds(windows)` and `me`. The page opens two
prepared live queries (`state` with `latest`, and `me`) and sends three
intents: `open`, `submit`, `collect`. The tries
are made in a background thread by `/miner.wasm`, which compares the
program it made with the hash the chain says before running it.

Proofs of work (the page's word for wins; "proofs" for short) are sent
together: when 16 wait, a minute after the first, or 20 seconds before
their round takes no more. The page says a proof's SHARES wherever it
says a proof: its weight over 10,000, which is how many times it beats
the round's target. A spin that found a proof always lands a match on
the reels, a better one the further past the target; a spin's points
(the reels' own game, on the device only) are shown and added whether or
not the spin found one.

**A page loaded again loses nothing that counts.** Proofs found and not
yet sent are handed to the plugin as they are found (`keep`), which
keeps them in a table of its own on the device, a row an account, held
by the host and not in the page's storage (an app's page is untrusted
code, and a browser may give it storage of its own under each address).
A page that opens asks for them (`kept`) and they wait again to be sent.
The plugin hands back none of a round the chain has since closed: it
drops them, by the chain's word (a later round opened), not by a clock.
What is earned and not collected is read from the chain, as always. The
figures that are only for show (proofs sent from this device, their
shares, the reels' points, the tries a second last made) and the
person's choice of a silent machine are kept the same way, in a second
table of the plugin's, a row an account (`count`, `mute`): the counters
go on where they were, and nothing is decided by them. THE PAGE KEEPS
NOTHING IN ITS OWN STORAGE, session or local. With nobody signed in the
points are counted while the page is open.

One call of the page still gets bytes back as hex text: `kept()`, which
passes no bytes itself, so the host answers its digests in capital hex
(issue #3154; the page lowers them). `keep` and `submit` pass bytes.
Inside the page, between the view and its background thread, a hash
still travels as hex text (`ui/src/miner/bytes.ts`): a follow-up.

After the app is installed again, a tab that was open holds the old
plugin with the new page, and the page says so: every tab of the network
has to be closed, a reload is not enough (issue #2705).

The machine's moving parts, three reels and the lever, are drawn on a
canvas over the cabinet's picture: directly with WebGL2
(`ui/src/machine/gl.ts`, `display.ts`, `lever.ts`), or with the 2D
canvas where a browser has no WebGL2 (`fallback.ts`). The page brings
no package of its own for this, and its three typefaces are files in
`ui/src/fonts` beside their licence: nothing is fetched from outside
the network.

What it weighs over the wire (brotli): the first screen 455 KB, of
which the cabinet's picture is 253 KB; signed in, the host's library
and the plugin are 266 KB more; the reels' picture (479 KB) is fetched
once the cabinet's shows.

## Starting it on a network

The package's install script lists the app in the store and sends
`startFaucet(pot, difficulty)`: 34.0277 of the token the network bills
in for each window (7,000 a day), the first round at one try in 16,384,
and no later round easier.
It does nothing where the network bills in no token yet. `start` and
`setPot` are the service's own to send.

## Measured (the Rust node's tester, arm64 macOS)

| What | Time |
|---|---|
| A round opened (its program of 19 to 33 KB made and installed) | 744 to 971 µs |
| One win checked | 4.3 to 11.3 ms |
| Sixteen wins checked in one transaction | 7.8 to 31.4 ms |
| `credit` | 244 to 266 µs |
| `claim` | 213 to 258 µs |

Where the network bills (VirtualServer's billing on, in the tester), what
a sender is billed to store:

| What | Billed bytes |
|---|---|
| A spin that opens a round (the round's program is stored) | 19,770 and 28,950 added, in two runs |
| One win sent | 127 added |
| An account's first `collect` | 635 added, 365 removed |
| A later `collect` | 435 added, 228 removed |
| A `collect` refused because no round of the sender's has closed | none: the sender's fuel is the same before and after |

(The times come from `report_what_the_actions_take_in_this_tester`,
which prints and is a report, not a test of a rule.)

Whoever's spin opens a round pays for storing its program, about what
150 to 230 wins cost to send. The row of all an account was ever paid
(`Paid`) is a key of 23 bytes and a value of 21: 63 billed bytes, once,
at the account's first payment in a token; later payments write it again
at the same size.

The service's wasm is 247,274 bytes (it holds the generator): it does
not run in one 64 KiB page. The page's miner makes about 2,000 tries a
second on one thread.

## Tests

- `service/src/tests.rs`: the chain tests, with the program on the node
  compared with the reference.
- `client-plugin/tests`: the plugin with a played host.
- `miner`: the page's module against the rules of `core`.
- `ui`: `yarn test` (the engine's test runs the built `/miner.wasm`).
- `ui/e2e/live.mjs`: a walk on a running chain as a new person, from the
  store's page to proofs taken and, with `WALK_LATER=1`, collected.
