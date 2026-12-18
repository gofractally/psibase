# `ex` (Rust service, package B): what the contract did not decide, and what the service does

The contract is `mocks/trade/build/` (`actions.md`, `service.schema`, `tokens-contract.md`,
`vectors/README.md`). This build follows change lists (1) to (3). Lists (8) and (9) (live events,
`report`, the index service's aggregates) are NOT in this build yet: they follow once the model's
vectors are regenerated for them.

The model's notes are `../model/CONTRACT-NOTES.md`; its numbers are cited as "model N". Where
both builds had to choose, they chose the same, and the shared vectors hold the choice.

## Readings shared with the model

1. **Memos** are constant plain words per kind of transfer (`data.w`): what a person reads in a
   wallet (model 1). `data` is one keyed pjson object, packed by the tree's coder (model 2).
2. **`insufficient funds`** is one read of SPOT(sender) per token before any transfer (model 3).
3. **`levels`** counts level legs that traded; a passed-over level (TS G1) counts toward the
   limit N7 but not in `levels` (model 4).
4. **A closed generation** keeps its `R` and `S` as they were at the close (`r0`, `s`); an order
   of a closed generation has left `min(floor(s * r0 / S), R)` (model 5).
5. **Order of transfers.** `claim`: PAID to SPOT, then (closed generation) LEVEL to SPOT, then
   the dust. `cancel`: LEVEL to SPOT first, then PAID to SPOT (model 7).
6. **`fault: due`** is tested in `cancel` and `cancelAll` too, since they pay what is claimable
   (model 8).
7. **`fault: spot`** is the refusal of S1's guard (model 9). No action asks for another
   account's spot row, so no chain test reaches it: `rules::tests` does, on the one function.
8. **E5** (dust to the pool) only when the last order leaves a CLOSED generation (model 10).
9. **Check order**: `filled too little` before `nothing done` (model 13); `overflow` of a post
   only bid's quote before `insufficient funds` (model 14).
10. **Events**: `enterPool` emits no `traded` (model 15; list (8) reverses this); `orderChanged`
    only for the sender's own order (model 16).

## Internal refusals the contract does not name

`fault: spot` (S1), `fault: book` (the book index names a level with no head or no generation),
`fault: generation` (an order's generation is missing). None is reachable on honest state.

## The token service as it is (facts the model's ledger did not have)

- **Precision is at most 8** (`Precision::new`). A share token of a base with more would be
  `overflow`; no such base can exist.
- **A token's total supply fits a u64** (`max issued supply exceeded`).
- **A token that may proxy anything cannot have given up recall, freeze and cancel**
  (`createWith` answers "a proxied token keeps take, freeze, cancel and issuer-sees-all"). So on
  this Tokens the `may_proxy` half of the listing rule (C3) is never the deciding test. It is
  kept (a later Tokens might allow it) and is tested by `chain::tests::the_listing_rule`, a unit
  test: no chain vector can reach it.
- **A frozen spot row of an unfreezable token** (A12) is made by freezing while the token is
  freezable and then giving freezing up (`setTokenConf`).
- **Denying a holder** needs a token that may proxy `accept`; such a token is refused at
  `open` by Tokens' own text and is `token not listable` at `createMarket`.
- **A wallet receives a stranger's transfer at once** only after `accept` AND `setState(token,
  1)`; otherwise it waits under its sender. `ex` pays only into SPOT rows (E6), which this does
  not touch.
- **Reads.** `getEscrow` answers the trustee and its sub-accounts, so `ex+1` reads the PAID,
  LEVEL and SPOT rows itself. (`heldBy` of `tokens+1` lists only rows held for somebody else:
  not PAID or LEVEL.)

## The vector driver (`tests/src/driver.rs`)

- Tokens' own refusals have the model's names in the vectors (`NoDeposits`, `MayNotWithdraw`,
  `NotOpen`, `HolderRejected`, and `insufficient funds` of a `tokens.transfer`): for any expected
  text that is not one of `actions.md`'s, and for every `tokens.*` step, only "refused" is
  compared.
- Token numbers are mapped by name: the chain numbers tokens as they are made. A market's share
  token takes the vector's number from its `marketCreated`.
- The tester starts a new block, a second on, after every push (reads too). A step's block is at
  the vector's time (plus a fixed shift) or a few seconds later; `traded.time` must be that
  block's time. Nothing else reads time (T0).
- Vectors that cannot be set up on the real Tokens (precision 18; more than a u64 funded; see
  above) are reported as such, by name, and fail the run until the model's ledger is corrected.
- A vector token with `mayProxy != 0` is made with none of the three settings and with issuer-sees-all (see above).

## The queries (`ex+1`)

- GraphQL as Escrow's query service serves it (`serve_graphql`). `quote` and `entry` run
  `ex::rules` dry over a world that reads the chain and writes to memory.
- `quote` with `atLeast` is a market order (`take`); without, `placeLimit`. No funds are read:
  the public root reads no caller, so `refused` is never `insufficient funds`.
- `me.orders` lists every order the account still has, resting or closed and not yet claimed
  away (the vectors expect closed ones, `open: false`).
- `audit` pages by level: `first` is the most generations walked before the page ends at the end
  of a level; `summed` is the page's own; the cursor is `side.rank`.
- NOT BUILT, and answering an explicit error rather than something made up: `trades`,
  `tradesAfter`, `candles` (the index service `ex+2`), `me.transfers` (Tokens' range read, R3).

## Building and testing

- The tests are compiled into the service crate (`#[path]` module in `service/src/lib.rs`): the
  tester's host functions are made by the `psibase::service` macro for the crate that holds the
  service only. `service/build.rs` lists the vector files (the tester has no folder listing).
- `tests/run.sh [filter]` after `build/env.sh`.
