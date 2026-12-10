# Bridge: decisions taken without the owner's word

Choices made while building, where the owner had not answered. Each is
one place to change. Newest first. (gofractally/psibase#2449)

## The front page (the portal), 2026-12-10

The coordinator's, where the owner's sketch left it open:

| | Decision | Why | Where to change it |
|---|---|---|---|
| P1 | The word is "network", not "chain" (the owner's sketch said "Connected Chains") | Every other page of the bridge and the wallet says network | `ui/src/lib/portal-words.ts`: `NETWORK`, `NETWORKS` |
| P2 | A network's address (its domain) stays per device: what the person typed, kept by the relay app's plugin | Relay keeps no address of another network by design; nothing on chain binds a domain to a network | `client-plugin/src/lib.rs` `networks` |
| P3 | No logo: a card's mark is the first letter of the name | Nothing confirms a logo; a fetched picture would look confirmed | `ui/src/portal/portal.tsx` `Mark` |
| P4 | "Proposed · waiting for this network's block producers" is where Add a network ends for a person | Only a network's producers accept a connection; there is no page for that | `portal-words.ts` `STATUS`, `WHAT_NEXT` |

The builder's:

| | Decision | Why | Where to change it |
|---|---|---|---|
| P5 | The totals are one NEW row for a (network, token) in the bridge's own table (`TotalsTable`), written in place by every transfer that leaves, is received, or is given back. No row and no event is added for a transfer | The bridge had no row of its own that a transfer writes (its token and vault rows are written once; the amounts are the token ledger's rows). So "kept in the row it already writes" could not be met: it is one more row write per crossing | `core/src/lib.rs` `count`, `Totals`; `service/src/lib.rs` `TotalsTable` |
| P6 | The row also keeps the figures of ONE day: the day of its last write. Read on another day they count as 0 ("Today: …") | The owner asked for "basic daily stats"; a day's figures cost nothing more in the same row. A history of days is the indexer's, later | `core/src/lib.rs` `Totals::with` |
| P7 | A transfer that was not received in time and was given back stays counted as sent, and is counted as "came back" beside it | It did leave; subtracting it would make a total go down | `Crossing::Returned` |
| P8 | Amounts in the totals are 128 bits wide (two halves in the row) | A running total of 64-bit amounts can pass 64 bits; a total must not stop a transfer or wrap | `TotalsRow` |
| P9 | One card for a network id: the connection this network's producers accepted where there is one, else the first known | Several can exist for one id; only an accepted one moves tokens | `query-service/src/lib.rs` `networks` |
| P10 | `/send` is the whole page a person's transfers live on, with the form first; `/history` (and `/account`, `/receive`) the same without the form | The steps after a send (finish, take back) are on the transfer's row; splitting them from the form would hide them | `ui/src/app.tsx` `view` |
| P11 | Connecting is asked of the relay app's plugin through the host; the bridge adds no action. The three calls are asked by name until the relay builder's branch is merged | The owner: the bridge asks the relay through the supervisor, then the joint transaction is signed | `client-plugin/src/portal.rs` |
| P12 | Step 2 of Add a network does not show the network's name unless this network already knows one for it: "Its name is confirmed when you connect it" | The name is proven only by the relay when it is connected; showing the other page's own word as a name would look confirmed | `portal-words.ts` `nameSaid` |
| P13 | "Finish on <network>" is a link to that network's own Add page with this network's address filled in, in a tab of its own | The same three steps, signed there by an account there | `portal.tsx` `finish-there` |
| P14 | A network with the same name as another known here is addressed by its id in the page's address (never shown as a label) | A name alone does not tell them apart | `portal-words.ts` `networkKey` |
