# LuckyBlock

A slot machine page that mines: people make tries in their browser and
share a pot of the network's token every seven minutes. One app in the
store (`minewasm`, shown as LuckyBlock, category games).

The node has no part in it that it does not have in every transaction.
A round's work is an ordinary wasm program, made on the chain and
installed as ordinary code; a win is checked by an ordinary `call` in
the sender's own paid transaction (gofractally/psibase#3116 says why
not a host function).

## The parts

| Folder | What it is |
|---|---|
| `core` | The rules, with no chain access: windows, the ticket, a try's two hashes, a win and its weight, the next difficulty, a share of a pot. The UI events (`LuckyUi`) |
| `generator` | The round's program, made from the round's seed: `generate` emits the wasm, `reference` says the same sum line by line in Rust |
| `service` | `minewasm`: opens rounds, installs their programs, checks wins, credits and pays |
| `query-service` | `minewasm+1`: compiled queries and the site |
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
input  = the last 8 bytes of sha256("luckyblock/share-input/v1\0" | ticket | nonce)
(low, high) = the round's program (input)
digest = sha256("luckyblock/share-final/v1\0" | ticket | nonce | low | high)
```

A try wins if its digest is below `2^(256 - difficulty)`. Its weight is
10,000 at that line, doubles as the digest halves, and is at most
10,000,000. `submit(window, nonces)` takes 1 to 16 nonces, ascending and
above every nonce of the account that the round took before; the service
calls the round's program once for all of them, after comparing the
installed code's hash with the round's, and refuses the whole
transaction if any is not a win.

The difficulty of a round is set from the round before it, toward 28
wins a window (one every 15 seconds), by at most 3 bits a round, between
4 and 64.

A round's pot is fixed when it opens. When the round takes no more
wins, `credit(window, account)` adds the account's share (the pot by its
weight over all the weight) to the one amount kept for the account, and
`claim` pays that amount in one transfer. The service pays from its own
balance and mints nothing: whoever funds mining fills it. A share the
balance does not cover waits until it does.

## What is stored, and what is told

One row of state; a row a round until it is paid; a row an account in a
round until credited; a row an account with something earned. No
history events. The UI events: `Round` and `Total` to everybody, `Held`
and `Earned` to the account, `Pot` and `Gone`.

The query service answers `state` and `rounds(windows)` to anybody, and
`held`, `stakes(account, windows)` and `earned(account)` to the account
itself only.

## The page

The plugin answers one schema (`client-plugin/api/schema.graphql`):
`state`, `rounds(windows)` and `me`. The page opens two prepared live
queries and sends three intents: `open`, `submit`, `collect`. The tries
are made in a background thread by `/miner.wasm`, which compares the
program it made with the hash the chain says before running it.

Lucky blocks (the page's word for wins) are sent together: when 16
wait, a minute after the first, or 20 seconds before their round takes
no more.

## Starting it on a network

The package's install script lists the app in the store and sends
`startFaucet(pot, difficulty)`: 34.0277 of the token the network bills
in for each window (7,000 a day), the first round at one try in 4,096.
It does nothing where the network bills in no token yet. `start` and
`setPot` are the service's own to send.

## Measured (the Rust node's tester, arm64 macOS)

| What | Time |
|---|---|
| A round opened (its program of 20 to 31 KB made and installed) | 744 to 916 µs |
| One win checked | 4.3 to 8.0 ms |
| Sixteen wins checked in one transaction | 7.8 to 31.4 ms |
| `credit` | 266 µs |
| `claim` | 253 µs |

The service's wasm is 245,855 bytes (it holds the generator): it does
not run in one 64 KiB page. The page's miner makes about 2,000 tries a
second on one thread.

## Tests

- `service/src/tests.rs`: the chain tests, with the program on the node
  compared with the reference.
- `client-plugin/tests`: the plugin with a played host.
- `miner`: the page's module against the rules of `core`.
- `ui`: `yarn test` (the engine's test runs the built `/miner.wasm`).
