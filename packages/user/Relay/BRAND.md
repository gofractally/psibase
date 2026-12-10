# A channel named by the chain it follows

gofractally/psibase#2448; relay.md "What a channel is called", RL-O44.
THE DESIGN, AS ACCEPTED AND BUILT on `claude/relay-brand`; the reference
is `INTERFACE.md`, "What a channel is called". The owner's words: "a channel can be
named according to the branding of the chain it is connected to, which is
something that can be attested via merkle proof relay", and "We know two
things about the channel, its attested name, and the DNS name we reach out
to. Both can be displayed".

## What is on head

| | |
|---|---|
| The network's name | One row of the service `branding` (`packages/user/Branding/service`): `NetworkName { name }`; "psibase" until set. It must be a valid account name, so it is at most 10 characters (`MAX_ACCOUNT_NAME_LENGTH`). Setting it creates the account of that name where there is none, and the accounts service refuses a new account of fewer than 8 characters: a new name is 8 to 10 characters. Relay checks only the upper bound |
| Who sets it | `setNetworkName(name)`, and only the account `branding` itself may send it. That account answers to its owner (`root` on a booted chain). The `Www` package's postinstall sets it once |
| What it emits | A history event, `networkNameChanged`. No merkle event: nothing of it can be proven to another chain today |
| Is `branding` on every chain | NO. It is in DevDefault, ProdDefault and PrivDefault. It is not in Minimal or TestDefault (the tester's set). So this is a REQUIREMENT TO STATE, as it is for `relay`: a chain that wants a name on other chains runs the Branding service under the account `branding`. A chain without it proves no name and its channels stay unnamed |
| The logo | A file of `branding`'s site (`/network_logo`), at most 32 KiB, set through the plugin. Too large for an event's value. OUT OF SCOPE; its hash could ride in the name event later |

## The name event

| | |
|---|---|
| Emitter, key | `branding`, the four bytes `name` |
| Value | pssz of `{ serial: u32, time: i64, name: String }`: a count of emissions on that chain, from 1; the emitting block's time in seconds; the name. `time` is the EMITTING CHAIN'S OWN block time: it is shown, and never used to decide anything |
| WHY the serial and the time are in the value | An `EventsClaim` names a checkpoint, not the event's block (the block is in the proof, which relay never sees). Two emissions inside one range of 128 blocks could not be told apart by the claim. With the serial in the value the order is exact and is the sending chain's own word; the time is what a page shows as "as of" |
| Nothing depends on what `emit` answers | The serial is branding's own row |

## When it is emitted

Merkle events are few (7 a transaction, a cap a block) and will not be paid
by gas, so "anyone, any time" would let anyone spend a block's budget.

| When | Who | |
|---|---|---|
| The name is set | `setNetworkName` itself | One event, in the transaction that changes the name |
| `publishName()` | Anyone, but REFUSED unless one of two things is so | (a) the last emission is at least 7 days old by block time; or (b) the chain's producers have changed since the last emission (branding keeps the consensus hash it last emitted under, and compares it with the status row's) |
| Why (a) | A proof is kept 30 days. One emission a week means four live proofs at any time, and a carrier always finds one less than a week old |
| Why (b) | A channel registered after a change of producers can prove only what was emitted under the producers it starts from: an older checkpoint cannot be proven from a later consensus. Without (b) a new channel could wait up to a week for a name it can prove |
| What it costs | At most one event a week and one a change of producers: one leaf hash (about 0.5 microseconds), one row in the merkle index for 30 days, and two small rows in `branding` for good (the serial and time; the consensus hash). One merkle event of the transaction's 7 |

## On the receiving chain

| | |
|---|---|
| `register(chainId, claim)` | Loses its free `name`. A channel begins UNNAMED |
| `setName(channel, checkpoint: Option<CheckpointClaim>, events: EventsClaim, serial, time, name, description, logo)` | Anyone. relay recomputes the leaf itself: emitter `branding`, key `name`, value the pssz of the three; requires it among the claim's leaves, the claim under a checkpoint of THAT channel (as `accept` does) and its digest a claim of the transaction. Refused if the channel holds a name with the same or a higher serial; a `name` longer than an account name (10 bytes) is refused |
| What the channel row holds | `name`, `nameSerial`, `nameTime`: from the event's value, nothing of the proof |
| relay+1 `chains` | `name` (or null), `nameTime`, and `sameName`: the other channels here that hold the same name |

## What it gives, and what it does not

| | |
|---|---|
| It is what that line of producers says of itself | Attested, NOT UNIQUE and not checked against anything. Pages say "calls itself …" |
| Staleness is one-way | A later serial replaces a name. Nothing removes a name the other chain has since changed and nobody has proven again. So the row keeps `nameTime` and pages show the name with its age ("as of 3 days ago") |
| A false line can prove ANY name | A channel built on leaked old keys, or simply another chain, can call itself what a third chain is called. So `sameName` exists: where two channels here hold one name, a page NEVER shows the name alone; it shows the provider's DNS name and a short chain id with it. A page shows those two beside the name in any case where it has them |
| The emitter is checked by account name | As `relay` is. On a chain where `branding` is not the Branding service, the name is whatever that account emits: still that chain's own word |

## Registering proves the name in the same press

| | |
|---|---|
| The carrier program, `--register` | Fetches the descent proof and, from `merkle+1`, the latest `branding` / `name` event with its proof; posts `register` and `setName` in one transaction. If no name event can be proven on the new channel yet, it registers unnamed and says so, naming `branding.publishName` on the sending chain |
| The plugin | It does not register (a receiving app's page does not). It gains `set_name(from_chain)`: relay's own transaction with the name's proof, as `void` is |
| Also in the branch | The carrier prints which channel it chose and why: named, declared by the service, or endorsed |

## Decided

1. Seven days between emissions on request, and one emission allowed after a change of producers.
2. The value is `{ serial, time, name, description, logo }` (the logo: the SHA-256 of the image the chain's `branding` site serves at `/network_logo`, or none) (the description: what the chain says of itself, at most 80 characters of plain text, proven with the name and kept with it); relay orders by serial; `time` is shown as "as of".
3. The Branding service is a STATED REQUIREMENT, a system service under the account `branding`. It is in DevDefault, ProdDefault and PrivDefault today; it was added to no boot set here. A chain without it proves no name.
4. A `setName` with the same or a lower serial is a no-op, not a failure.
5. The Branding package depends on the Merkle package. Merkle is in every boot set today (Tokens depends on it), so this adds it nowhere.
6. `setNetworkName` fails if its emit fails. Once merkle events run on their own thread and cannot fail, the only way that emit fails is the cap on merkle events a transaction or a block.
7. A chain booted with Www is named `network` by Www's postinstall, so its first name event (serial 1) says `network`; the name its owner then sets is serial 2. (`network` is 7 characters: Www has the accounts service allow it first.)
