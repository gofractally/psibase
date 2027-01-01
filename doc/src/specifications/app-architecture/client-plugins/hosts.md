# Hosts and views

[Client plugins](../client-plugins.md)

- **The [broker](#broker-behavioral-parity)** sets the rules for communication between
  modules. Each host instantiates modules and carries messages between them.
- **`psicl`**: full-screen terminal. It owns the frame around the view in front, the event
  socket, HTTP, storage under `~/.psicl`, and its vault process. Keys in its vault are
  exportable to start with.

- [Browser host](browser.md) — workers, frames, sessions and the signing bridge.
- [Web pages](pages.md) — adopting `clientPlugin()`, local tables and the app a page speaks for.
- [Preferences and settings](settings.md) — what belongs to the user and what belongs to an app.
- [Terminal host](terminal.md) — process lifetime, shared state and navigation.
- [Files and commands](files.md) — choosing files and invoking app commands.
- [Browser sign-in for the terminal](handoff.md) — the passkey hand-off and its limits.
- [Legacy coexistence](migration.md) — which dependencies work during migration.

## Broker behavioral parity

The browser loads `supervisor.wasm` and `psicl` links `psibase_broker` directly.
Both builds use the same [Rust implementation](../client-plugins.md#shared-client-infrastructure). The WebAssembly interface lets
JavaScript call the broker; a Rust host can call it directly. The planned desktop
host would follow the same [policy](../client-plugins.md#the-principles).

**The broker decides whether confirmation is required. The host decides how to
ask.** For example, if a transaction requires confirmation, `psicl` can prompt the
user. The [browser has no prompt yet](browser-status.md#consent), so it must refuse
the transaction. Neither host may treat a missing prompt as approval.

The [planned conformance tests](work.md#engineering-tasks) should check that both
builds require confirmation for the same transaction under the same conditions.
Host tests should check the prompt or refusal separately.

## The vault

The vault is the security domain that holds signing keys. In the browser it is a
TypeScript site on `vault.<network>` (`packages/user/Vault/ui`); in the terminal it
is `vault.wasm` (`rust/psibase_vault`) in a separate process. They share derivations for
the vault secret, roots and settings keys, not a runtime. Whether to
[share the module](work.md#browser-vault) remains open.

The **legacy key store** is the supervisor's older `localStorage` store. It once held
signing keys; its sealed records still supply the app's session and query token.
See [browser signing](browser.md#signing-and-the-legacy-bridge).

### Sealed runs

An app can keep data that only ONE wasm module of its own may read. A plugin calls
`host::sealed_run(module, method, records, args)`. The host fetches
`/client/sealed/<module>.wasm` from the asking plugin's own app's site and hands the vault
the bytes; the vault opens the records with a key made from the account, the network, the
app and the SHA-256 of those bytes, runs the module in a walled frame, seals what the
module says to seal, and answers the module's public result. The plugin never holds the
key or the opened bytes. A changed module opens nothing the old one sealed, and another
app that serves the same bytes opens nothing this app sealed. The vault approves
nothing: whether a person lets a package run is the host's to ask.

Code that many apps share is kept once: `host::sealed_run_shared(package, module, hash,
method, records, args)` runs the module of ANOTHER package's site for the asking plugin's
app. The module is named by the SHA-256 of its bytes, and the host hands the vault the
file only if it has that hash. The key is the asking app's, as above. A sealed module may
also call up to four libraries, each a sealed module that its import names by package,
name and hash; the host fetches one when the vault says its runner lacks it, by the same
rule. A library gets no key and no records, and the key stays the calling module's.

Built in both hosts. The interface a sealed module is built to, the key and the checks are
in `packages/user/Vault/README.md`, "Sealed runs"; `examples/sealed-sum` is a module in
Rust. In a terminal `psicl` fetches the module's file and its vault process runs it, under
the same rules and bounds, with the key made of the same vault secret
(`packages/user/Vault/README.md`, "In a terminal"). A record sealed in a browser opens in a
terminal that was signed in through the browser, and the other way. A terminal signed in
with a key file holds no vault secret, and its sealed runs fail `vault-locked`.

## What an account is called

An account is a 64-bit number. A name that compresses into 55 bits is read back from its
number alone. Every other name is HASHED: the number does not give the name back, its own
text is `#` and 13 characters (`#jjd2ptpohohaa`), and the spelling is kept only in the
account's row in Accounts. So **a plugin holds numbers and compares numbers, and asks for
text only to word something for a person.** A sentence worded from a hashed number reads
"only @#jjd2ptpohohaa moves it"; an account's text compared with the user's name is unequal
for the user's own account when it is hashed. These are host services of a client plugin
(`psibase_client_plugin::host`); a view has neither, and asks its plugin.

| Service                                               | What it does                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ----------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `account_names(numbers: [AccountNumber]) -> [String]` | what each account is called, in the order asked. At most 64 numbers a call (`names::MAX_ACCOUNT_NAMES`): more is refused (a failure of the kind `host`) and nothing is asked of the node. A number whose name is read from it is that name, with no request. A hashed one is the spelling Accounts stores for it; a numbered account (`+N`) is its primary's spelling and `+N`. An account with NO stored spelling is answered with the text of its number (`#...`): an answer like any other, so the call does not fail for it and the rest is answered |
| `account_of(spelling: String) -> AccountNumber?`      | the account a person means by a name they typed: its number, only where a row is stored under EXACTLY that spelling (a name, or a name with `+N`). None: nobody registered it; or the row of that number has another spelling (two spellings can have one hashed number, and the first registered holds it); or the text is no name (a capital letter, a space, a `#...` text, nothing), for which the node is not asked                                                                                                                                 |
| `rt::user_number() -> AccountNumber`                  | NOT a host service: the signed-in user's number, computed in the plugin from the name the host signed it in with. No host is asked. With nobody signed in it is the null account, 0, as `rt::user()` is empty; no account has that number, so nothing compares equal to it                                                                                                                                                                                                                                                                               |

`AccountNumber` is the plugin library's own (`psibase_client_plugin::AccountNumber`, one
`value: u64`): the same 8 bytes as the chain's. Between a module and a host that is not Rust
the broker writes a number as a string of digits (a JSON number where it fits one), both
ways.

**The rule, which every host keeps.** It is written once in Rust
(`psibase_client_plugin::names`: `Directory`, `typed_number`, `account_of_answer`; `psicl`'s
driver and a played host answer by it) and once in the browser
(`shared-ui/lib/account-resolver.ts`, `names` and `numberOf`), and one file of cases holds
all of them to it (`rust/psibase_client_plugin/tests/data/host-account-names.json`):

1. **One read at most.** The hashed numbers of a call whose spelling is not known are ONE
   request to Accounts (`accountNames`, answered row by row from the key, 64 at most), made
   as the signed-in user and at the floor, as every read is. `account_of` is one read each
   time it is asked.
2. **The node's word is checked.** A spelling is taken only if it is a name whose number is
   the number asked. Anything else is treated as not stored: the `#` text is answered, and
   the spelling is neither shown nor kept. A node cannot make a client word another
   account's name.
3. **What was read is kept FOR THE ASKING APP ONLY**, 2048 spellings an app, the oldest
   dropped first. Never one store for all apps: a plugin has a clock, and an answer that
   needs no request comes sooner than one that does, so with one store an app could tell
   which accounts ANOTHER app had named. The app is the one the BROKER says asked, never a
   word of the plugin's. A number another app already asked about costs this app its own
   request. In the browser the same holds for every name the host reads (`host/pql.ts`): an
   app's reads, its subscriptions and what its plugin answers its pages use that app's part,
   and the host's own questions a part no app shares.
4. **A miss is not kept.** An account with no stored spelling is read again the next time it
   is asked (it may have been registered since). `account_of` keeps nothing. A spelling
   never changes once it is stored, so what is kept is not refreshed, and a plugin may keep
   what it was answered.
5. **A fork drops everything kept, for every app** (the browser with its floors; `psicl`
   when a subscription ends with the kind `reset` or the event socket is gone). An answer
   that was on its way is given to the plugin that asked and is not kept.
6. **Said with nobody to answer** (a notification), nothing is read.

A host without the two services answers "no such method" (`Error::is_unknown_method`): then
the text of the number (`AccountNumber::text`) is all there is. A plugin's own tests are
answered by `names::testing::Played`, which is the rule above over the rows a test gives it.

**Implementation.** The runtime has `host::account_names` and `host::account_of`
(`psibase_client_plugin/src/host.rs`) and `rt::user_number` (`rt.rs`), with the rule and
the played host in `names.rs`. The broker carries both calls. The browser's host answers
them (`Supervisor/ui/src/host/host.ts` through `pql.ts` and
`shared-ui/lib/account-resolver.ts`), and so does `psicl` (`driver.rs`, `Naming`).
Tests: the cases of `psibase_client_plugin/tests/data/host-account-names.json` in
`psibase_client_plugin/tests/names.rs`, `driver::tests` and `host/account-names.test.ts`;
`psibase_broker/tests/names.rs` (two apps' plugins, the app the broker names); and
`host/live-wasm.test.ts` (a real plugin through the real `supervisor.wasm`). These use
played hosts. Not built: a wording helper for a plugin's sentences; one request shared by two
calls of an app that ask the same number at the same time (each makes its own).

## Which code checks a key

A claim names the code that checks its key by the hash of that CODE (all 32 bytes of the
hash of the code as it is stored), and an account's record holds that hash beside each key
(`doc/consensus/claims.md`). Which checker ACCOUNT holds the code of a hash NOW is in no
record: it is the node's own list, which every host answers at `GET /common/checkers` to
anybody (40 bytes an entry: the account's number, then the hash of the code it holds). A
client plugin reads only its own service's query doors, so it cannot ask for that list
itself. This is a host service of a client plugin (`psibase_client_plugin::host`); a view
does not have it, and asks its plugin.

| Service                  | What it does                                                                                                                                          |
| ------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| `key_checkers() -> [u8]` | the body of `GET /common/checkers` exactly as the node gave it, as bytes. It takes no arguments, and the host does not read the list: the plugin does |

Between a module and a host that is not Rust the broker writes the bytes as hex text, as it
does `read_file`'s.

**The rule, which every host keeps:**

1. **Nothing of the call is read.** No argument chooses a host, a path or an account: a
   body that says anything, or that cannot be read at all, changes neither what is asked of
   the node nor what is answered.
2. **One request for each call**, to the host of `transact`, with
   `Accept: application/octet-stream`, AS NOBODY: no token goes with it, whoever is signed
   in. The list is the same for everybody, and an answer that refuses it says nothing about
   the user's sign-in.
3. **Nothing is kept.** The code an account holds may be replaced at any block, so the next
   call asks again, and what one call was answered answers no other.
4. **Only the list is an answer.** The bytes are given only for status 200 with the content
   type `application/octet-stream`, and they are given as they came: the host does not read
   them, so a body it could not read as a list goes to the plugin unchanged. A 200 is the
   list when the MEDIA TYPE of its content type is `application/octet-stream`: the part
   before the first `;`, trimmed, letters' case not counted, as HTTP has it; the not-bytes
   sentence quotes the content type as it came, and one that is EMPTY or only spaces is said
   as `(no content type)` by every host, never as `()`: a browser's host cannot tell an empty
   header from a missing one. No bytes,
   answered so, ARE an answer: the empty list is the node's to say. Anything else FAILS the
   call, with the kind `host` (the host could not get what was asked), in words: for another
   status, the status and the node's own words (404: the node has no such path); for a 200
   that is not bytes, the content type it came as; for a node that was not reached, why. ONE
   kind, and the words tell the three apart:
   `the node did not say which code checks a key (404): <the node's words>`,
   `the node did not say which code checks a key: its answer is not bytes (<content type>)`,
   `the node did not say which code checks a key: it was not reached (<why>)`. (The node's
   words are at most 200 characters, and where it gave none nothing follows the status;
   where it named no content type, `no content type` is said.) It is not `refused`: that is
   said of a query of the plugin's own service. Nothing ever stands in for a list that could
   not be read.
5. **Any client plugin may call it**, and it is one of its app's own reads: where a host
   makes an app whose reads keep failing wait, this one waits and counts with them. A view
   or a page gets nothing new by it.
6. **It gives nothing to write with.** What a claim names is checked where a transaction
   leaves, as before.
7. **Said with nobody to answer** (a notification), nothing is read.

A host without the service answers "no such method" (`Error::is_unknown_method`). In the
browser the request is the one every page's reader of the list makes (common-lib
`checkers.ts`, `fetchCheckersBytes`; `Supervisor/ui/src/host/host.ts`, `keyCheckers`).
