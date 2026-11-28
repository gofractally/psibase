# favor-watcher

Watches an FX rate and keeps a two-way Favor rate posted with a short expiry.
If it stops, the offers expire and stop being taken.

Each update is the same four `st_fx_ofr` actions the UI's "two-way rate" form
posts (each direction, for each debt side). The rate comes from Wise `/rates`.
The token is read from `WISE_API_TOKEN` in a `.env` file here or in the Favor
directory, and is passed to `curl` on stdin so it never appears in a process list.

## Run

Dry run (prints, sends nothing):

    cargo run -- --poster john --limit-a 500 --once

Keep it running and post for real:

    cargo run --release -- --poster john --limit-a 500 --spread-pct 1 \
        --ttl-secs 900 --interval-secs 60 --send --key /path/to/john.pem

`cargo run -- --help` lists every option. Needs `psibase` and `curl` on the path.

## What it does each check

- Fetches the rate. A jump larger than `--max-jump-pct` between two checks is
  treated as a bad feed: nothing is posted, and the last post expires on its own.
- Posts when there is no live post, when the market has moved by half the
  spread, or when the last post is a third of the way to expiring.
- Quotes `market * (1 - spread)` one way and the inverse less the same spread
  the other way, with limits of `--limit-a` and the same value in B at market.

## Not done yet

- No second price source. A wrong feed that stays steady will be quoted.
- No inventory skew: it doesn't change prices as you end up owed one currency.
- `--send` has been run once against a local chain, unsigned. A remote chain
  needs `--key` and hasn't been tried.
- Actions go out as packed bytes (`rawData`), not JSON. The CLI looks actions
  up by canonical name, and `st_fx_ofr` becomes `stqfzjur`, which the schema
  lookup misses. `packed_offer_matches_fracpack` checks the bytes against what
  the service's own `fracpack` produces. If the action's fields change, the
  packer has to change with it.
