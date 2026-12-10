# Bridge: decisions taken without the owner's word

Choices made while building, where the owner had not answered. Each is
one place to change. Newest first. (gofractally/psibase#2449)

## The front page (the portal), 2026-12-10

The coordinator's, where the owner's sketch left it open:

| | Decision | Why | Where to change it |
|---|---|---|---|
| P1 | The word is "network", not "chain" (the owner's sketch said "Connected Chains") | Every other page of the bridge and the wallet says network | `ui/src/lib/portal-words.ts`: `NETWORK`, `NETWORKS` |
| P2 | A network's address (its domain) stays per device: what the person typed, kept by the relay app's plugin | Relay keeps no address of another network by design; nothing on chain binds a domain to a network | `client-plugin/src/lib.rs` `networks` |
| P3 | No logo: a network's mark is the first letter of its name on a colour made from its id | Nothing confirms a logo; a fetched picture would look confirmed. Replaced by the proven picture when relay has one | `Relay/ui/src/pages.tsx` `Mark`; `ui/src/lib/portal-words.ts` `hueOf` |
| P4 | WITHDRAWN by the redirect (R6): no page says that anybody must accept a connection | | |

The builder's:

| | Decision | Why | Where to change it |
|---|---|---|---|
| P5 | The totals are one NEW row for a (network, token) in the bridge's own table (`TotalsTable`), written in place by every transfer that leaves, is received, or is given back. No row and no event is added for a transfer | The bridge had no row of its own that a transfer writes (its token and vault rows are written once; the amounts are the token ledger's rows). So "kept in the row it already writes" could not be met: it is one more row write per crossing | `core/src/lib.rs` `count`, `Totals`; `service/src/lib.rs` `TotalsTable` |
| P6 | The row also keeps the figures of ONE day: the day of its last write. Read on another day they count as 0 ("Today: …") | The owner asked for "basic daily stats"; a day's figures cost nothing more in the same row. A history of days is the indexer's, later | `core/src/lib.rs` `Totals::with` |
| P7 | A transfer that was not received in time and was given back stays counted as sent, and is counted as "came back" beside it | It did leave; subtracting it would make a total go down | `Crossing::Returned` |
| P8 | Amounts in the totals are 128 bits wide (two halves in the row) | A running total of 64-bit amounts can pass 64 bits; a total must not stop a transfer or wrap | `TotalsRow` |
| P9 | One card for a network id: the connection this network's producers accepted where there is one, else the first known | Several can exist for one id; only an accepted one moves tokens | `query-service/src/lib.rs` `networks` |
| P10 | `/send` is the whole page a person's transfers live on, with the form first; `/history` (and `/account`, `/receive`) the same without the form | The steps after a send (finish, take back) are on the transfer's row; splitting them from the form would hide them | `ui/src/app.tsx` `view` |
| P11 | WITHDRAWN by the redirect (R1): the bridge connects nothing; it asks the relay app whether a relay exists (R3) | | |
| P12 | WITHDRAWN (R4): relay's own page shows what the exported name bytes say, read by relay's plugin (`offered`) | | |
| P13 | WITHDRAWN: after Connect the person goes back to the app that asked; the other direction is made the same way from that network when somebody there sends | | |
| P14 | A network with the same name as another known here is addressed by its id in the page's address (never shown as a label) | A name alone does not tell them apart | `Relay/ui/src/lib/words.ts` `keyOf` |

## The redirect: Token Bridge and the relay app's page, 2026-12-10

Taken without the owner while building his redirect (networks to the relay app's page; the bridge about tokens and action).

| | Decision | Why | Where |
|---|---|---|---|
| R1 | The relay app's page is a new page package, `packages/user/Relay/ui`, served from relay's own site; it is "Networks" in the dock's list | The owner: the bridge UI was taking on what belongs to the relay UI | `Relay/ui`; `Relay/service/Cargo.toml`; `rust/psibase_client_plugin/apps.txt` |
| R2 | The bridge's plugin lost `offer`, `offered` and `connect`, and its check window lost the "which network are you" question. What is left of relay in the bridge: reading `networks` (for the totals and the one line), and `relay_to` | Nothing of relay's is added by the bridge | `client-plugin/src/lib.rs` |
| R3 | The bridge asks at the SEND PRESS, before any window opens: `relay_to(address, back)` is relay's `need`. Its `needs-user` is the question "No relay exists to this network. Would you like to create one?" and Create hands that need to the library (`proceed`) | The person agrees before anything opens; where relay answers with any other refusal the bridge goes on and reads relay's list once the other network said which it is | `ui/src/app.tsx` `send` |
| R4 | To connect, relay's page needs the other network's own bytes (who its producers are, its name). They come from a small window of that network's relay app (`/offer.html`), opened on the Look up press (through the dock's bar when framed); it answers by itself and the asking page closes it | Only that network can export them, and relay's `connect` takes bytes; nobody need be signed in there and nothing is signed there | `Relay/ui/src/lib/windows.ts`, `Relay/ui/src/offer/main.ts` |
| R5 | An address that comes with the Add page (another app's request) is filled in, and the look-up waits for the person's press | A browser opens a window only on a press | `Relay/ui/src/pages.tsx` |
| R6 | "Connected" is the only state shown in the ordinary case. Where relay's row says the connection is not usable (`endorsed` false today), the badge is "Not ready yet" with one line: "Nothing can be sent to it or received from it yet." No word about who must do what | The owner: automatic approval with normal block confirmation; TMI | `Relay/ui/src/lib/words.ts` `badgeOf` |
| R7 | The return address is never in the Add page's address bar: it is in relay's own record of the request (`wanted`, `finish`) | An address of relay's page must not be able to send a person where a stranger chose | `Relay/ui/src/lib/routes.ts` |
| R8 | The pages `/add` and `/network/<name>` the bridge had for a day now open the bridge's front page | No legacy code: they were never on head | `ui/src/lib/routes.ts` |
| R9 | A token's mark is its first letter on a colour made from its name; figures are three small tiles (held or issued here, transfers, moved) | No token picture is proven either | `ui/src/app.tsx` `token-tile` |
| R10 | Test networks are named by default (`alpha-net`, `beta-net`; the demo's `open-net`, `closed-net`) with a one-line description set through `branding.setDescription`; no picture is set: the neutral mark stands until relay proves one | The owner asked for readable branding; a picture nothing proves would look confirmed | `live/two-chains.sh`, `live/open-closed.sh` |
