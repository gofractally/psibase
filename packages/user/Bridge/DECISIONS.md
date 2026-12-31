# Bridge: decisions taken without the owner's word

Choices made while building, where the owner had not answered. Each is
one place to change. Newest first. (gofractally/psibase#2449)

## The two lists that are read by pages, 2026-12-31

gofractally/psibase#3656: the plugin's `deposits` and `holdings` answer
one page, and ask the wallet once for each token of a page. The
builder's:

| | Decision | Why | Where to change it |
|---|---|---|---|
| L1 | Both lists are read from their start only (`first`, `after`); `last` and `before` are refused. With no size a page is the first 100 | The chain's two lists are walked upward from a token's number; nothing reads them from the end | `client-plugin/src/lib.rs` `forward` |
| L2 | What is locked comes with the FIRST page of `holdings` only | It is not a part of the paged list: a later page would ask for it and give it again | `client-plugin/src/lib.rs` `holdings` |
| L3 | `wrappedTokens` is still a plain list, with `first` and `after` and 101 rows at most; `deposits` answers `{ rows hasNextPage endCursor }` | What reads `wrappedTokens` as a list still does. `deposits` has to be able to say "more may follow" with no row (L4) | `query-service/src/lib.rs` |
| L4 | One `deposits` request asks about at most 400 tokens, then answers what it found and where to go on | An account's deposits are found by asking about each token the bridge can hold: the token service has no list of a holder's rows by the account they are for. A list by account needs one there, or a table of the bridge's own | `query-service/src/lib.rs` `MAX_SCAN` |
| L5 | The page shows the first 100 rows of each list and "Show more" under a list that goes on. When something changes, each list is read again from its start | Nothing is asked on a timer, and a change costs one call a list however far the person had read | `ui/src/hooks/use-bridge.ts` `showMore` |
| L6 | The terminal view shows the first 100 rows of each list and does not say when there are more | As it does for transfers (20). A line for it is the view's to add | `cli-view/src/lib.rs` `LISTED` |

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
| R3 | The bridge asks relay (`relay_to`, which is relay's `need`) AFTER the typed address's own window has said which network it is, and hands relay that answer as where the network is reached. Relay's `needs-user` is the question "No relay exists to this network. Would you like to create one?"; Create hands that need to the library (`proceed`) | Nothing on a network binds an address to a network. Asked before the window, relay can only ask the address itself through the `outside` call, which a person must first allow for `relay.<address>`: a first-time sender would get a refusal about host lists in place of the question. The window is opened for every send anyway. Where relay answers with any other refusal the bridge reads relay's list and Create is a plain link to relay's Add page | `ui/src/app.tsx` `check`; `client-plugin/src/lib.rs` `relay_to` |
| R4 | To connect, relay's page needs the other network's own bytes (who its producers are, its name). They come from a small window of that network's relay app (`/offer.html`), opened on the Look up press (through the dock's bar when framed); it answers by itself and the asking page closes it | Only that network can export them, and relay's `connect` takes bytes; nobody need be signed in there and nothing is signed there | `Relay/ui/src/lib/windows.ts`, `Relay/ui/src/offer/main.ts` |
| R5 | An address that comes with the Add page (another app's request) is filled in, and the look-up waits for the person's press | A browser opens a window only on a press | `Relay/ui/src/pages.tsx` |
| R6 | "Connected" is the only state shown in the ordinary case. Where relay's row says the connection is not the one in use (`endorsed` false), the badge is "Not in use" with one line: "This connection is not in use." No word about who must do what | The owner: automatic approval with normal block confirmation; TMI | `Relay/ui/src/lib/words.ts` `badgeOf` |
| R7 | Another app's request arrives at `relay.<network>/approve.html?request=<id>&user=<account>` (the host's address for it) and is the Add page; the address asked for and the return path are never in the address bar: they are in relay's own record (`wanted`, `finish`). Signed out there, Sign in comes first; open as another account, the page says so and offers to open as the asked one | An address of relay's page must not be able to send a person where a stranger chose | `Relay/ui/src/lib/routes.ts` |
| R8 | The pages `/add` and `/network/<name>` the bridge had for a day now open the bridge's front page | No legacy code: they were never on head | `ui/src/lib/routes.ts` |
| R9 | A token's mark is its first letter on a colour made from its name; figures are three small tiles (held or issued here, transfers, moved) | No token picture is proven either | `ui/src/app.tsx` `token-tile` |
| R10 | Test networks are named by default (`alpha-net`, `beta-net`; the demo's `open-net`, `closed-net`) with a one-line description set through `branding.setDescription`; no picture is set: the neutral mark stands until relay proves one | The owner asked for readable branding; a picture nothing proves would look confirmed | `live/two-chains.sh`, `live/open-closed.sh` |
| R11 | A network's branding is its ONE proven profile document. A card shows the display name, description and icon from this network's own store where the profile is kept here (for anybody; no call leaves this network); otherwise the proven account-form name and the neutral mark, and for the person signed in the plugin's `profile` / `logo` are tried quietly (they reach `ipfs.<address>` only under that person's list of outside hosts). The proven name is shown small under a display name that differs. The page checks, hashes and keeps nothing. The Token Bridge's line uses the display name and asks for the icon through the bridge's plugin (`logo(chain)`) | The owner's design, as relay's builder shaped it | `Relay/ui/src/pages.tsx` `useShown`; `Relay/ui/src/lib/relay.ts`; `client-plugin/src/lib.rs` `logo` |
| R12 | BOTH DIRECTIONS IN ONE VISIT: after Connect here, "Connect this network on <name> too" opens that network's window ON THAT PRESS (the look-up's window was closed when it answered, so that the person is back on this page) and hands it this network's own claim and name (bytes from this network's relay plugin). The window shows what they say as its own relay plugin reads them, Sign in where nobody is signed in there, and one button, Connect: that network's relay's own transaction. For a person with no account there, one line and the link to that network's own Add page stay under it | The owner: a user with an account on both sides sets up both in one go | `Relay/ui/src/offer/main.ts`, `Relay/ui/src/pages.tsx` `connect-there` |
| R13 | Send form: To first, then token and amount; the two explanatory paragraphs (how a send works, how one comes back) are behind an (i) beside their headings | The owner: less narrative, details behind (i) | `ui/src/app.tsx` `Section` |
| R14 | The wallet's grant to list tokens is the Token field's own button, "Choose from my tokens", with no sentence | The owner: the line above the form read as narrative | `ui/src/app.tsx` `balances-not-seen` |
| R15 | The box shown before the other network's window opens keeps the address, one line and Continue; the three sentences about what the press does are under a closed "What happens next" | Sentences that explain, out of the way of the press | `ui/src/app.tsx` `where-more` |
| R16 | "Keep <name>'s profile here" appears after Connect only where the network has a profile, with one line ("Uses a little of your storage. Then everyone on this network sees its name, description and icon."). In the other network's window the same is a ticked box beside Connect ("Keep its profile here too: …"), done by the same press as a second transaction; where it cannot be fetched the connection stands and the window says it can be kept later | One press each side, and the person sees what the storage buys | `Relay/ui/src/pages.tsx` `keep-profile`; `Relay/ui/src/offer/main.ts` |
| R17 | "Show this network's icon" says in one line which host the device would ask (`ipfs.<address>`) and that a page cannot add it to the person's list yet. It leads nowhere: a browser has no screen for the list of outside hosts (the supervisor says so itself: `host-entry.ts`, "until the supervisor's own screen for it exists"). The same sentence is the refusal of Keep where the document cannot be fetched | No screen exists to lead to; a link to nothing would be worse than the sentence | `Relay/ui/src/lib/words.ts` `iconNeeds`, `cannotKeep` |
| R18 | Everything a profile says is set as text, one line where it is a name or a description, and cut to a length (name 60, description 200, about 2000, eight links of label 60 and address 200). A link is shown as its label and its address in full and is not made a link | The other network's own words: never markup, never a place to click that a stranger chose | `Relay/ui/src/lib/relay.ts` `text`, `fetchProfile` |
