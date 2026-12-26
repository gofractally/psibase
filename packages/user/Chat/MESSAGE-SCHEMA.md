# An app's message schema

The ruling: **each app publishes a schema for its message API** — for what its instances send each other
through the dock's peer introducer (`dock.peer`, `x-intro`), the on-chain mailbox, and a data channel. Chat is
the first user. The mechanism is general; nothing in it is Chat's.

Three things here AWAIT THE OWNER and are marked so: strict or warn (§6), types or rpc (§7), who sees an
instance id (§8).

## 1. What the tree already does for a schema

| what | where | how it is published |
|---|---|---|
| a service's actions and tables | `rust/cargo-psibase/src/main.rs` (the schema-gen build, about l.856–940), `package.rs` (about l.837) | generated from the Rust types by a binary run under psitest; shipped in the `.psi` as `service/<name>.json` |
| a client plugin's interface and local tables | `rust/psibase_client_plugin/src/macros.rs` (`export!`, the `schema(out)` export, about l.120–170), `rt.rs` (`schema_raw`) | built with `psio::pssz::schema_ir::SchemaBuilder`; a pssz `Schema` the wasm hands out |
| a service's query schema | `rust/psibase/src/serve_http.rs` (about l.209–233), `host.rs` (`PQL_SCHEMA`) | served by the app's own site at `GET /pql-schema` |
| an app's static files | the service's `[package.metadata.psibase] data` directories, `site-store = "files"` | in Files, served at the app's subdomain |

So: schemas are generated from Rust types, they are pssz, and an app serves its own at a fixed path of its site.

## 2. The mechanism chosen

**The app's site serves one static pssz file, `/message-schema`**, generated from the Rust types that are the
messages. It follows `/pql-schema` (same place, same kind of thing) and costs nothing on chain beyond the file.
It is not in the service schema because a message API is not the service's: Chat's messages are made and read
by its plugin, and most never touch the service.

The helper is two modules of `rust/psibase_client_plugin` (a plugin and a view already depend on that crate):

- `src/message.rs` — the envelope, the published document, the `messages!` macro (declare once: name, clear or
  sealed, type, largest body, what is only ever inside a sealed one, the calls), `pack`, `open`, the clear/sealed
  check, and `describe` / `describe_inside` (any message rendered from the published schema alone, for a tool
  that has no type of the app's).
- `src/message_calls.rs` — the pairing of a request with its replies (§7). On its own so it can be taken out.

The file is written by a test (`UPDATE_SCHEMA=1 cargo test -p chat-core --test schema`), committed
(`site-settings/message-schema`, 29,491 bytes) and compared by the same test on every run: a change to a
message type that is not also a change to the published file fails.

## 3. The envelope

One record, pssz, on every carrier. Defined once in Rust (`message.rs`); the dock's TypeScript mirror
(`Home/ui/src/peer-schema-codec.ts`) is held to it by byte vectors both sides test
(`rust/psibase_client_plugin/tests/data/message-envelope.hex`).

```
MessageEnvelope {
    app:     String (<= 32)   the app's account name
    type:    String (<= 32)   a name of the app's schema
    version: u32              the schema version the sender packed with
    sealed:  bool             the body is ciphertext
    body:    bytes            the type's pssz, or its ciphertext
    id:      Option<u64>      a call's id (§7); absent on a plain message
}
```

Cost: 21 bytes + the two names — **29 bytes on a Chat `mail`**, against a body that is already padded to a
size bucket. The absent `id` costs nothing.

The published document:

```
MessageSchema {
    app, version,
    messages: [ MessageType { name, sealed, inside, schema } ]   (<= 256)
    calls:    [ MessageCall { name, request, reply } ]           (<= 64)
}
```

`schema` is the pssz of a psio `Schema` whose root is `message.<name>`. `inside` names the sealed type a
message is only ever found within (Chat's `message` in `mail`); such a type is never an envelope's type.

## 4. Clear and sealed

Each type is declared one or the other, and the helper refuses the mismatch both ways on pack and on open:
a sealed type sent clear, a clear type claiming to be sealed. A reader of the schema can therefore see what
an observer of the carrier sees.

Chat's types (`core/src/schema.rs`, app `chat`, version 3):

| type | | what protects it |
|---|---|---|
| `mail` | sealed | sealed to the recipient's pinned chat key; holds a `message` |
| `intro` | sealed | sealed to the recipient's pinned key; holds an `introduction` |
| `knock`, `welcome` | clear | signed with the sender's chain-registered key; no content (§9) |
| `room-line` | clear | a public room's line: signed by its author, readable by anyone by design |
| `room-note` | clear | a note on a message of a public room (it is taken back; it is the pinned one, or none is): signed by its author, readable by anyone by design. The signature says who wrote the note, not that they may: what a device believes of a line or a note, and passes on, is decided in `core/src/room.rs` |
| `room-ask`, `room-answer` | clear | one device's ask of another for a public room's earlier messages, or for the notes made while it was away, and the answer. Unsigned, because nothing is believed for their sake: every line and note in an answer is signed by its own author and judged by the asker like any other, the asker takes only what it asked for, and what an answer says beyond them (that it left nothing out, that the room starts there) is one peer's word |
| `hello`, `proof` | clear | the channel handshake; they carry public keys and proofs only |
| `part`, `typing`, `ack`, `call`, `call-offer`, `call-answer`, `call-bind`, `summary`, `have`, `want`, `fetched`, `state` | clear in the envelope | only ever on an already encrypted channel between two verified ends (the carrier rule below) |

Which type may ride which carrier is also declared once (`Carrier::takes`): the mailbox takes `mail` only;
`dock.peer` takes `intro`, `knock`, `welcome`, and `part`; a channel takes everything but those three,
`room-line`, `room-note`, `room-ask` and `room-answer`; a room's carrier takes those four and nothing else. A type
on the wrong carrier is refused. A frame of a room's carrier is as large as a channel's (16 KiB): an answer with
earlier messages fills one (at most 16320 bytes, 64 lines and 65 notes), and a line and a note keep their own
bounds inside it.

`part` THROUGH `dock.peer` is the one case of a `part` outside a verified channel, and it carries one thing
only: the pieces of a sealed `intro` that is larger than the introducer passes in one blob (4096 bytes; an
offer or an answer with many candidates). Each piece is a `part` of at most 3900 bytes of the `intro`
envelope's own bytes, so what is clear in it is ciphertext; the receiver keeps pieces only from its own
account and accounts it knows, puts them together, and takes the whole only if it is an `intro` envelope no
larger than a frame, which is then verified like any other (`client-plugin/src/direct.rs` `peer_part`). The
same `part` already carries an `intro` over the chain's signal.

**No legacy path.** A mailbox row that is a bare `Sealed` (what was written before this) is not an envelope:
it is dropped and acknowledged.

## 5. Versions

Additive. One number for the whole schema, raised when a type is added. A receiver handed a higher version
reads a type it knows by its own definition and refuses a name it does not know. A type's meaning never
changes under its name: a changed message is a new name.

**One type was changed in place, and why that broke nothing.** `room-line` gained `after`: at most 3 ids of the
newest messages of the room that the writer's device held when it wrote the line, inside what the line signs, so
that a reader can tell that a message named by a line it holds is missing. That is a changed type under an old
name, which the rule above forbids. It was done once because no client has ever sent a `room-line` (§10): there
is no older line and no older reader of one. The number stayed 1 for it.

**Version 2** adds `room-note`: one more name, as the rule says. Every envelope Chat packs says version 2 from
then on; a reader of version 1 reads each type it knows as before, and refuses `room-note` as a name it does not
know.

**Two more changes in place, for the same reason.** No client has ever sent a `room-line` or a `room-note` (§10):
there is no older one and no older reader of one, and the number stays 2. `room-line`: the `id` its writer picked
is gone, and `salt`, 16 random bytes of the writer, stands in its place. A line's id is computed by every device
from the line's author and from what the author signed (`core/src/clear.rs`, `room_line_id`). `room-note`: its own
`id` is gone too (computed the same way, under a label of the notes' own); and "taken back" names its line by a
record: the line's id and, when the line's own author takes it back, the 32 bytes that author signed, by which
anybody sees that the note's author wrote the line. And `room-line` gained `expire`: the seconds after which the
line ends by its writer's own wish, 0 for none of its own; when a line ends is one function, `line_end` in
`core/src/room.rs`.

**Version 3** adds `room-ask` and `room-answer`: two more names, as the rule says, and the call `earlier` that
pairs them. Every envelope Chat packs says version 3 from then on. `room-line` and `room-note` did not change
with it: a room's name is one type in the Rust code now (`RoomName`), and it packs as the text it was.

**One more change in place, for the same reason.** No client has ever sent a `room-ask` (§7): there is no older
one and no older answerer of one, and the number stays 3. No field of `room-ask` or `room-answer` changed and
both pack as they did. What changed is what one value says: `most` 0 with a range is AN ASK FOR NOTES ALONE, by
which a device that was away asks for the notes made since. It is answered with no line and with the notes
inside the range the newest first, whatever they say, a note's place being its time and then its id; an answer
of 65 notes may have more under the last, and the asker asks that peer on from there. Before, such an ask was
answered with the notes in the order of their kinds, which cannot be asked on (`ROOMS-DESIGN.md` section 12; the
rule is in `core/src/held.rs`).

## 6. What the dock checks — STRICT OR WARN AWAITS THE OWNER

`dock.peer` checks the envelope's HEADER, on the way out and again on delivery, and never looks at a body:

- it is an envelope, and its `app` is the app of the page that sent it (`bad-envelope`);
- the type exists, at that version, as a top-level type of the app's published schema, and clear/sealed
  agrees (`unknown-type`);
- the app publishes a schema at all (`no-schema`);
- the call rules of §7 (`unsolicited-reply`) and the instance of §8 (`no-instance`).

The schema is fetched once per app per session, and again (at most once a minute) when an envelope names a
higher version than the one held; if the type is still not published, `unknown-type`.

**One constant, one code path:** `PEER_SCHEMA_STRICT = true`, `Home/ui/src/peer-schema.ts:29`, read in `check`
of the same file and nowhere else. Strict refuses; `false` passes the same verdict on with a console warning.
Strict is the working default because nothing but Chat uses `dock.peer` yet. **Under strict an app with no
schema sends nothing** — that is the ruling taken literally; the owner may prefer warn while apps catch up.

The mailbox service does not check the envelope: it stores opaque bytes, and the receiving plugin refuses
what is not one. Whether the service should is not decided.

## 7. Calls — TYPES OR RPC AWAITS THE OWNER

Types are the base. A call is an optional declared pairing over them: `name: request type -> reply type`,
live only. It documents what answers what; it promises no answer.

- The caller gets **0..N replies, each labelled with the replier's full address**. The dock never picks one.
- The dock passes a reply only to the instance that asked, once per replying instance, within 15 s
  (`CALL_MS`), and only from where the request was sent. Anything else is `unsolicited-reply`.
- A call is never queued: an envelope with an `id` is refused on the mailbox path.

Chat declares `knock: knock -> welcome`, `call: call-offer -> call-answer`, `sync: summary -> have`,
`fetch: want -> fetched`, `earlier: room-ask -> room-answer` (a room's lines and notes are kept by every device
and are no call's half; the ask and its answer are kept by nobody, so they alone carry an `id` on a room's
carrier; no client sends them yet). In use: `knock` (through the dock), and `sync` and `fetch` over a data channel between
two devices of one account (`client-plugin/src/direct.rs`: each device asks the other what it holds of a space
and then for what it lacks; a `have` list longer than one frame goes on in plain `have` frames after the reply).
`call` is for the calls, which are not built.

On the app side: `dock.peer.send` / `dock.peer.call` in the page library
(`CommonApi/common/packages/common-lib/src/dock.ts`); in Rust, `Pairing` (`message_calls.rs`), which is
without I/O — the page carries the bytes — not an async function.

If the owner rules for types only, `message_calls.rs`, `Home/ui/src/peer-calls.ts`, the `calls` list and the
envelope's `id` come out and nothing else moves.

## 8. Addresses and instances — VISIBILITY AWAITS THE OWNER

An address is (account, app, instance). An instance is one dock connection: `x-intro` gives each socket a
random 64-bit id. Omitted, a message goes to every instance of the account; every delivery and reply carries
the sender's full address. The id is set by the node and the dock, never by a page. It is a routing label,
not a key: nothing derives from it and nothing of it is on chain. The mailbox stays account-level.

Working default, **not ruled**: the id is fresh per connection, so another account cannot follow a device
across sessions. For one's own instances a stable local id and a name the user gives ("phone", "laptop"),
kept in the app's sealed settings in Files, is **designed, not built**.

## 9. The knock

An account with no chat key cannot be sealed to, and nothing is ever sealed to any other key. So:

- the message is held on the sender's device, as before;
- the sender's page sends ONE `knock` — clear, signed with the sender's chain-registered key, carrying no
  content — as a call through `dock.peer`, and records that it did in the chat's state map (so once per
  account, on all the sender's devices);
- the recipient's plugin verifies it against the sender's key row on chain and shows "X wants to write to
  you";
- once the recipient has a key, it answers `welcome`; the sender pins the key **from the chain's row**, not
  from the welcome, and releases what waited.

Open:

1. A knock reaches only a recipient who is online. It is not sent again. Should the mailbox take a clear
   `knock` for a keyless account? The service is unchanged: it does not.
2. Several instances of the recipient may each answer; the sender acts on the first valid `welcome` and the
   rest change nothing. (The dock still delivers all of them.)

## 10. Not done

- Calls are not built, so `call`, `call-offer`, `call-answer`, `call-bind` are declarations. Every other channel
  type is sent and taken by the direct carrier (DESIGN.md, "Transport": as built).
- Chat's CLI view decodes nothing yet; `describe` exists and is tested for it.
- The stable id and name of one's own instances (§8).
- The room line and the room note are types with sign and verify; nothing sends one.
