# Psibase method names

The [120 proposed spellings](suggestions.csv) come from 34 services, interfaces and query handlers at [68523387ad](https://github.com/gofractally/psibase/tree/68523387adcf65f663a65b82892c033fe4403267). The list gives a reason and a source location for each suggestion. It proposes API changes for review. All deployed spellings stay in place.

## What to change first

| Today | Proposal | Why |
| --- | --- | --- |
| `setSnapTime` | `setSnapshotInterval` | The argument is seconds between snapshots. |
| `accWithKey` | `accountsByActiveKey` | This query selects accounts by the active key. |
| `regEvIdx` | `registerEventIndex` | A caller can recognize both the operation and the object. |
| `disk_ref_quote` | `quote_disk_refund` | This quotes the payment for giving back storage. |
| `limit`, `cancel` | `placeLimitOrder`, `cancelLimitOrder` | Identify the order type alongside stops. |
| `claim` | `claimLiquidationSurplus` | Separate a borrower's payout from a maker's proceeds. |
| `addliq`, `remliq` | `addLiquidity`, `removeLiquidity` | Both full names already fit the original PSIO encoder. |

Prioritize ambiguous names where the wrong interpretation changes money, permissions or timing. Retain clear calls like `transfer`, `repay`, `getAccount` and `getBalance`. Keep familiar terms such as CPU, ID and NFT. Preserve local spelling conventions, including Rust services that use snake case. Exchange's single-word calls leave the choice open, so the proposed multiword names follow Tokens and Hosts.

## Why the comparison needs pairs

The sample deliberately targets abbreviations and unclear verbs. It covers 62 system, six local and 52 user service declarations. Median length rises from 9 to 18 characters. Twenty-eight proposed names exceed 20 characters. Use the same rows on each side of a comparison. A broader scan of all methods measures a different population.

| Encoder | Existing names recovered | Proposed names recovered |
| --- | ---: | ---: |
| [PSIO at fe1b43a](https://github.com/gofractally/psio/blob/fe1b43a67f98ee958fff1d03c440a5a3a264c570/python/src/psio/_names.py) | 82/120 | 15/120 |
| [November hybrid model](https://github.com/gofractally/psibase/blob/b0a71d5720d237c716dea799577439aadfef5e45/experiments/method-names/action_name_model.py) | 119/120 | 95/120 |
| Compact PSIO model `0885e99b9e06` | 120/120 | 120/120 |

Each score counts names whose full lowercase spelling survived encoding and decoding. The historic measurements use the corresponding Python reference implementations. The compact model was checked using the Rust PSIO codec. The November model uses the revision in its saved `action-name-training/current.json`. Original PSIO hashes 19 existing spellings and changes characters in 19 others. For the longer proposals it hashes 103 and changes characters in two. For example, `execTrx` survives while `executeTransaction` hashes.

There is also a dispatch issue. The old encoder gives the example names `read_v2` and `readqvi` the same number, `626391682641`. The compact encoder keeps these identifiers distinct. A [Rust schema test](../../rust/psibase/tests/service_schema.rs) declares both in one service and checks the generated callers.

The compact model also recovered all 579 names in the [current declaration scan](../../tools/methods/data/core.txt). Together with the 120 proposals, all 699 distinct lowercase spellings received different IDs. Training includes current and proposed spellings, so these numbers measure coverage of known APIs. Use held-out RPC and service methods to estimate how often newly written names will fit.

Every proposed spelling is distinct after case folding and avoids the existing names in the declaration scan. The `service` column identifies the scope. Changing Exchange's `cancel` leaves Tokens' `cancel` alone. A future shared-interface change such as `getDlgsSys` needs a coordinated update across implementers and callers. Recheck numeric uniqueness within each dispatch scope before adopting any rename.
