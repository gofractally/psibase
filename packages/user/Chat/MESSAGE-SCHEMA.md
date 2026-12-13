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
(`site-settings/message-schema`, 28,120 bytes) and compared by the same test on every run: a change to a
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

Chat's types (`core/src/schema.rs`, app `chat`, version 2: the envelopes sealed to and signed under the accounts' key roots; version 1 was the stand-in keys and is not read):

| type | | what protects it |
|---|---|---|
| `mail` | sealed | sealed to the recipient's pinned key in Chat (from its key roots); holds a `message` |
| `intro` | sealed | sealed to the recipient's pinned key; holds an `introduction` |
| `knock`, `welcome` | clear | signed with the sender's chain-registered key; no content (§9) |
| `room-line` | clear | a public room's line: signed by its author, readable by anyone by design |
| `hello`, `proof` | clear | the channel handshake; they carry public keys and proofs only |
| `call-offer`, `call-answer`, `call` | sealed | every signal of a call: sealed to the other account's key in Chat and signed by the sender's, on whatever carries it; each holds a `message` whose body is a call's signal. The offer and the answer carry the DTLS fingerprints (DESIGN.md, "Calls, AS BUILT") |
| `part`, `typing`, `ack`, `summary`, `have`, `want`, `fetched`, `state` | clear in the envelope | only ever on an already encrypted channel between two verified ends (the carrier rule below) |

Which type may ride which carrier is also declared once (`Carrier::takes`): the mailbox takes `mail` only;
`dock.peer` takes `intro`, `knock`, `welcome`, `part`, and the three sealed types of a call (`call-offer`,
`call-answer`, `call`); a channel takes everything but `mail`, `knock`, `welcome` and `room-line`. A type on the
wrong carrier is refused. A call's signal is never put in the mailbox.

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

Chat's schema is at VERSION 3 (calls). The context a key is derived under and a signature is made under names
the version AT WHICH THE TYPE WAS DEFINED AS IT IS (`chat_core::keys::since`): `chat/mail/2` stays `chat/mail/2`,
so what was sealed before version 3 still opens; the three call types are `chat/call-offer/3`,
`chat/call-answer/3`, `chat/call/3`. ONE EXCEPTION TO "a changed message is a new name", said plainly: version 2
declared `call`, `call-offer`, `call-answer` and `call-bind` as clear types for calls that were not built. Nothing
ever sent one. Version 3 defines the first three as sealed types and removes `call-bind`; a version 2 receiver
refuses them (it expects them clear, on a channel), which is what it should do with a call it cannot take.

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
`fetch: want -> fetched`. In use: `knock` (through the dock), and `sync` and `fetch` over a data channel between
two devices of one account (`client-plugin/src/direct.rs`: each device asks the other what it holds of a space
and then for what it lacks; a `have` list longer than one frame goes on in plain `have` frames after the reply).
The pairing `call: call-offer -> call-answer` stays declared; Chat's calls send the two types as plain messages
(no `id`): an offer goes to an account and is answered by ONE of its devices, later, after a person pressed
Accept, which the dock's short wait for replies is not for.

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

- (Calls are built: version 3. `call-bind` is gone: what it bound is inside `call-offer` and `call-answer`.)
- Chat's CLI view decodes nothing yet; `describe` exists and is tested for it.
- The stable id and name of one's own instances (§8).
- The room line is a type with sign and verify; nothing sends one.
