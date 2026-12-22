# Fuel

[Client plugins](../client-plugins.md) / [Transactions](transactions.md)

## Storage costs

_What storage costs_ is asked of the same plugin by any other: `vserver`'s client plugin has
`disk_cost(bytes)`, which answers the price now, written with the billing token's decimals
and label (`0.0153 psi`), of taking that many billed bytes of objective storage from the
market. A plugin can query only its own service, so this is how one shows a price before the
user stores something. A transaction is charged once, for the net of the rows it adds and
removes, and a row is billed what the node counts it as: with `n = key + value`,
`n + 12 + n*n/256` up to 178 bytes and `n + 136` above (`psibase::storage_cost`; the resource
service's `rowCost` query works it out and `storageCost` says the three numbers;
gofractally/psibase#2509). Bytes an account stores are
taken from its reservation first and cost nothing then; freeing storage pays no tokens: the
bytes return to the account's reservation (gofractally/psibase#2445). The same plugin's
`quote(bytes)` says the price in its three parts (the curve's, the network's surge, the
account's own surge) and what giving reserved disk back pays; `overview()`, `holding()`,
`history()`, `reserve(bytes)` and `give_back(bytes)` are what `vserver`'s page and terminal
view show and do (`packages/system/VirtualServer/client-plugin/README.md`).

## Automatic refills

A network bills every transaction to the account that sends it, from that account's fuel
(tokens the resource service holds for it). Keeping it up is client work, and it is the
resource app's own: **before a transaction is signed the broker asks the fuel app's client
plugin** (`top_up(tx)`) whether it adds anything. If the user has auto-fill and their fuel is
low, that plugin adds its service's `refresh_res` and has the wallet's plugin add the transfer
into the user's fuel (`tokens.refuel`: a plugin adds only its own service's actions), both to
a handle the broker holds; they go first in the transaction. _Which app is asked_ is a host
setting (the resource service's name, `vserver`; `clpsi`: `$CLPSI_FUEL_APP`), not something a
plugin or a view can say. _The user is not asked about what is added:_ their auto-fill setting
on the device is their word for it, and whether a transaction needs their approval is decided
by what was asked for before anything was added. The plugin has 8 seconds; if it fails, is
late or does not exist, the transaction goes on as it was: keeping fuel up never fails the
transaction it travels with. A transaction the chain refuses for want of fuel fails with the
kind `out-of-fuel`.

The browser host selects the fuel app with `set_fuel_app`. `FUEL_TIMEOUT_MS` in
`rust/psibase_broker/src/broker.rs` sets the deadline. The resource plugin's `refill`
decides whether the balance is low. The host checks the following narrower condition.

## What the host checks

_Fuel is the one case where another service's action is signed unasked._ The `fuel` leading
actions are accepted only if they conform to a PINNED SHAPE, checked from the bytes alone
(so it survives a move to an origin that cannot ask a plugin). _The shape is the protection,
and the only one._ The broker obtains these actions in a transaction of its own from the fuel
app's plugin (`top_up`, asked by the host, with the fuel app as the origin: nothing on the
asking page's chain can add to it), and `fuel` is its word for how many they are; but the
check does not compare the prefix with "what the host obtained": every place that checks is
handed the prefix inside the request it checks, so that comparison would compare the prefix
with itself. Whatever is marked as fuel must be exactly these two actions with these
arguments, whoever made them:

| #   | service   | method        | arguments (pssz)                                                                                                                                                                                                                                                                                                                                                                                                                                           | what is required                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| --- | --------- | ------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 1   | `tokens`  | `transfer`    | `token_id: u32, from: Address, to: Address, amount: Quantity { value: u64 }, memo: String (max 80), data: bytes, flags: TransferFlags, terms: Terms` (each one byte; flags: 1 a merkle event is asked for, 2 the transfer waits; terms: the terms the sender expects of the escrow it pays into, 0 for nothing stated), with `Address { trustee: Account, beneficiary: Account, kind: Kind (one byte), tag: Tag (a 64-bit number, 0 for none) }`, 25 bytes | `from` = `{ u, u, 0, 0 }` (the user's own balance); `to` = `{ vserver, u, 31, 0 }` (the user's OWN fuel: the billing service's kind for it); `0 < amount <= top-up level` from the user's device setting, which must be on; `token_id` = the network's billing token; `memo` EXACTLY `Refilling resource buffer` (the text the resource app's plugin writes: no text a page chose); `data` empty; `flags` 0; `terms` 0; the bytes are the canonical packing of those arguments |
| 2   | `vserver` | `refresh_res` | none: the one byte `00` that packing no arguments gives                                                                                                                                                                                                                                                                                                                                                                                                    | exactly that byte                                                                                                                                                                                                                                                                                                                                                                                                                                                              |

Exactly these two, in this order, each sent by `u`; and no other action of `vserver` later
in the transaction. The setting is the DEVICE'S: one row the resource app's client plugin
keeps in the host's own table for the user (`AutoFill`: on, percent, top-up level; changed
with no transaction), which the host reads from its table itself, never from what the plugin
says in passing. With no row: on, below 20%, up to the account's initial amount, which is
the oldest movement into its fuel in the token service's history (one query of `tokens`).
Whether the network bills and in which token is one query of the resource service
(`getBillingConfig { enabled token }`). All are read only when there is a prefix. _The bound
is an integer of the token's smallest unit_, from the row or from the history's raw amount,
never from a decimal's text. A row that is not exactly the plugin's row is refused, not
replaced by the defaults. When
the network cannot be asked, the refusal says that, not that auto-fill is off. The memo is
one constant of the resource app's client plugin (`REFILL_MEMO`), which a test holds equal
to the pinned text. _What this protects:_ both actions
move the user's own tokens into the user's own fuel and raise the user's own limits, by an
amount the user's own setting bounds; nobody else gains, and a user who has turned
auto-fill off on the device is never refilled. (The setting is a row the resource app's own
plugin writes: that app is trusted with it, as it was trusted to ask for the action that
changed the setting on the chain.)

`fuelShape` and `readAutoFill` in `Supervisor/ui/src/host/consent.ts` enforce the
per-refill limit. They do not check the current balance, the shortfall or the frequency
of refills. The plugin also writes the device setting. See [refill policy](work.md#refill-limits).

The implementation references are `AutoFill::default_setting`, `top_up` and `REFILL_MEMO`
in `packages/system/VirtualServer/client-plugin/src/lib.rs`, and `KIND_FUEL` and `FUEL_MEMO`
in the host. The executable checks use kind 31, despite the plugin comment mentioning
type 2. The service's `conf_buffer` row is not the device setting.
