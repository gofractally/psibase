# Evidence in a transaction

[Client plugins](../client-plugins.md) / [Transactions](transactions.md)

A service may accept an action only if the transaction carries _evidence_: a claim that one
of the chain's verify services checks against a proof before any action runs (a finality
proof of another chain, a receipt's inclusion). The claim sits among the transaction's
claims and its proof at the same place among the proofs, as the signer's key and signature
do. A client plugin adds it with `host.submit_with(actions, evidence)`
(`Transaction::evidence(verify_service, claim, proof)`), and these rules hold on every host:

1. **Which verify service is the host's to say, from the chain.** A plugin of app `a` may
   name `a`'s own account, or an account that ONE installed package INSTALLS AS A SERVICE
   together with `a`'s own service (both are among that package's `services` and its
   `accounts`) where that package's owner is the account that owns `a` (the `packages`
   service's installed packages; the owner by `auth-delg`). **A package that only NAMES
   accounts never counts** (gofractally/psibase#2461): `ReservedNames` lists a thousand
   accounts, every app and every verifier among them, and installs none as a service; read
   as an app's package it would make every account in it one package with every other. The
   ownership half matters:
   `packages.postinstall` records what its sender says under the sender's own name, so only
   the owner of an app speaks for it. And a package's row is of the day it was installed:
   such an account is allowed only if its owner NOW, read from `auth-delg`, is still `a`'s
   owner AND its auth service NOW, read from `accounts` (`getAccount(accountName) {
authService }`), is `auth-delg`: that service answers an owner row whether or not the
   account still uses it, so a row alone does not prove control, and the same holds for
   `a`'s own owner (an account with no owner there is not allowed). Nothing is cut: a package that
   installs more than 64 services beside the app gets no list at all, every evidence of
   that app is refused, and the client says why. The broker has no I/O: the host reads the list
   (`Broker::set_allowed_verifiers`; the broker asks for it with the host call `verifiers`
   and the transaction waits) and the broker refuses anything else. With no list, every
   evidence is refused. The chain's key verifiers (`verify-k1`, `verify-r1`,
   `verify-br1`, `verify-384`) are refused whatever a package lists. That list is the `psibase` crate's
   allowed verifiers of every key type (`KeyType::allowed_verifiers`,
   `rust/psibase/src/verifier.rs`; a test in `psicl` holds the two together). A new key
   type is added to it in the same change as its verifier.
2. **Only on a transaction that needs no question: the view that started it is the opener's
   app's, and every action is the opener's app's or was added by its own service's plugin
   with its word that the user allowed it** (`add_allowed`, gofractally/psibase#2463). A
   transaction under a standing permission (`submit_under`) carries none, and one with
   evidence that would need the user's word (another app's view started it, or it holds
   another app's action that nobody said the user allowed) is refused, not asked about.
   Evidence authorizes nothing by itself and names no sender: it is consumed only by an
   action that recomputes the claim and requires it. There are two doors:
   - `submit_with`: the plugin's own transaction of its own service's actions, with its own
     evidence.
   - **`SharedTransaction::evidence(verify_service, claim, proof)`** (the host call
     `tx_prove`): a piece ATTACHED to a shared transaction, and no action with it. Who may
     attach is who may add (`tx_add`): the opener, or a plugin serving a request the opener
     made for that transaction; the handle alone is not enough. **Each piece is the
     attaching plugin's**: the broker stamps it with that plugin's app (`Submit.evidence_by`;
     a plugin cannot say whose a piece is) and rule 1 is applied for THAT app, so a plugin
     that was asked into a transaction brings only what its own package's verify service checks,
     and the opener cannot name the other package's verifier itself. This is how one app's
     action carries a proof another app's verify service checks: bridge's plugin opens its
     transaction with `bridge.receive(...)` and asks relay's plugin, which attaches
     `verify-rly`'s claim to it, as an exchange asks the wallet for a deposit into its transaction.
   - **Attached evidence needs no question**, because it adds no action: the transaction is
     still only the page's own app's actions, which are signed unasked with or without a
     proof.
   - **An action from another app still needs that app's approval.** The broker must
     have the joining plugin's `add_allowed` declaration. An action that would require
     confirmation or `submit_under` cannot accompany evidence. See [signing checks](signing.md).
     The bounds of rule 3 are the transaction's, over everybody who attaches.
3. **Bounds, in the contract, checked by the broker and again by the host before it signs:**
   at most 8 pieces in a transaction; a proof at most 1 MiB; the proofs of one transaction at
   most 1 MiB together; a claim 1 to 64 bytes (`host::MAX_EVIDENCE`, `MAX_PROOF`,
   `MAX_PROOFS_TOTAL`, `MAX_CLAIM`). **A host's signer may take less, and a plugin author
   should size a proof for the smallest:** in the browser, the [legacy bridge](browser.md#signing-and-the-legacy-bridge)
   packs the transaction through `transact` (the host that makes the transaction itself
   keeps the same bound, so that what is served does not depend on who makes it), whose `add-evidence` takes a
   proof of at most **262,144 bytes** (256 KiB) and the claims AND proofs of one
   transaction together at most **1,048,576 bytes** (`open_tx_table.rs`, `add_evidence`;
   `host/consent.ts`, `SIGNER_MAX_PROOF`, `SIGNER_MAX_EVIDENCE_BYTES`). So four proofs of
   256 KiB, which the contract allows, are four bytes of claims too many in a browser. The
   browser host refuses what is over either with a message explaining the limit before the transaction is started; the terminal signs up to the
   contract's bounds. The bounds are the client's because a node does not
   bill a proof to the sender today (gofractally/psibase#2367): a proof is checked in a
   context of its own under the node's proof watchdog (`ForkDb.hpp`, `proofBC.verifyProof`;
   `BlockContext::verifyProof`), while `transact` bills the packed transaction's bytes,
   which hold the claims and not the proofs, and the transaction's own time
   (`Transact.cpp`: `netBytes` of `startTransaction`, `cpuNs` of `endTransaction`). For the same reason the fuel app is asked
   nothing about evidence: a quote for a charge the chain does not make would mislead.
4. **Opaque.** The claim and the proof are the plugin's bytes. No host interprets them and
   they have no part in which keys sign: claims = the signer's key claim, then the
   evidence's claims; proofs = the signature, then the evidence's proofs; in the plugin's
   order. What is signed is the transaction with those claims.
5. **The signer's key claim always comes first.** An auth service finds the signer's claim
   among the transaction's claims, so evidence never stands where it would be: a
   transaction WITH evidence always has the signer's key claim at claim 0. An account
   whose auth service asks for no key (`auth-any`) therefore sends no evidence through the
   browser host (its transactions without evidence are signed as before); if an app must
   take evidence from such an account, that is a case to design, not one that works by
   accident.

## Implementation

- **Runtime and broker.** `host.submit_with` and its bounds are in the runtime
  (`rust/psibase_client_plugin/src/host.rs`). The broker applies its rules: the host's list
  of an app's verify services, the key verifiers refused, and the rules for shared
  transactions above.
- **Terminal.** `psicl` reads the list from `packages` and `auth-delg`, puts the claims
  after the key's claim and the proofs after the signature, and says what a transaction
  carried. `packages/deprecated/EthBridge/tests/evidence_test.py`, run by hand, publishes an
  ETH bridge deposit with its proof from a client plugin against a node.
- **Browser host.** `supervisor.wasm` exports `host_lists_verifiers` and `set_verifiers`
  and hands the host call `verifiers` (`{"app"}`) to the host as JSON; a submit's evidence
  comes inside the transaction's one packed record (`SubmitCall`: each piece's verify
  service by its account's number, the claim and the proof as bytes, and for each piece
  the number of the app whose plugin attached it), and the list goes back to
  `set_verifiers` as one packed record too (`Verifiers`: each account by its number, or
  the record's word that the list could not be read, which is not an empty list).
  The host reads the list from the chain with nothing of the plugin's
  (`host/verifiers.ts`, the terminal's rule and requests: `accounts` `getAccount`,
  `auth-delg` `owner`, `packages` `installed`, the auth services and the owners now)
  and answers the broker. The signing check reads it again at each of its three places (the
  host, the frame of the page that asked, the signing frame's side) and treats a transaction
  with evidence as a case of its own: never under `submit_under`, never asked about, the
  bounds again. The signing frame's side adds each checked piece through the legacy
  `transact` plugin's `add-evidence` and compares what is pushed with what was checked,
  claims and proofs included; the key claim in front must be the key the vault signed with
  and its proof the signature it made, and a transaction with evidence always has it.
- **Limits in the browser.** The browser proof limits above apply. An account that signs
  with no key sends no evidence, and one that signs with anything but one key cannot use the
  host. The broker keeps the list until the host ends; the terminal forgets it when the
  app's module changes; the check's own reads are of the moment. A plugin can send a host
  call named `verifiers` itself: all it obtains is a new read of its own app's list (the
  app is the broker's stamp, never an argument; one read at a time for an app).
- **Tests.** `host/evidence.test.ts` and `host/host-evidence.test.ts`
  (`Supervisor-ui-tests`). `e2e/client-host.mjs`, run by hand, reads the pushed claims and
  proofs from the bytes. With the test service `VerifyMirror` (`packages/psibase_tests`, a
  service carrying the verify flag) deployed on the test app's account, it shows a
  transaction with evidence applied through the browser host and a wrong proof refused by
  the chain; without `VerifyMirror` its evidence steps hold what is pushed and expect the
  node's refusal.

The browser path spans `rust/psibase_broker/src/wasm.rs`, `host/verifiers.ts`,
`host/consent.ts` and `packages/system/Transact/plugin/shared/open_tx_table.rs`.
