# Record and delivery

[Client plugins](../client-plugins.md) / [Hosts and views](hosts.md) / [Terminal sign-in through the browser](handoff.md)

**The record** is JSON, UTF-8, these members, all required:

```json
{"v":3,"chain":"<the network's chain id, hex>","account":"alice","keyType":"secp256k1","privateKey":"<WIF, or a PKCS #8 PEM document>","expires":<seconds since 1970>,"secret":"<32 bytes, hex>"}
```

`secret` is THE ACCOUNT'S VAULT SECRET: what the passkey gives for this account on this
network (`P` in `packages/user/KeyRoots/APP-KEYS-DESIGN.md`, section 2), and what everything
the browser's vault holds for the account is made from: the two key roots and the master the
account's key in every app comes from, each app's secret and settings key, the wallets. The
owner's ruling is that a terminal is trusted like a browser, so it is handed the same thing.
(Version 2 of the record carried the two roots and the master instead; version 3 carries the
secret alone and the terminal's vault derives those three from it. The label in `h` and in
`info` below is still the text "psibase cli-login v2": it names the sealing, which did not
change.)

The terminal hands the secret to its VAULT PROCESS and to nothing else. That process holds it
IN MEMORY ONLY: no file, no passphrase and no keychain entry holds it; while the terminal's
vault is locked it lies in a box sealed to the lock's public key, in that process's memory;
it is gone when that process ends or the account is signed out of the terminal, and only the
next sign-in through the browser hands it over again. It is NEVER EXPORTED: no operation of
the vault process answers it or anything derived from it but public keys, signatures, a
box's secret and an app's sealed or opened bytes. From it the vault process answers its
plugins' `app_decap`, `app_sign`, `app_pub` and `app_xpub`, and seals and opens an app's own
data of the account (`app_seal`, `app_open`: the same key, bound text and wrapping as the
browser vault's, so a file sealed in the browser opens in the terminal and the reverse), as
the browser's vault does. Those calls are made to clpsi, THE CLI SUPERVISOR, which asks its
vault: no key of the account goes into a view's or a plugin's wasm.

A record without `secret`, or with one that is not 32 bytes, is refused: a sign-in through
the browser always hands it over (an account signed in from a KEY FILE has none, and a
plugin that asks for its key in an app is told `vault-locked`, with the way on). What
`secret` gives whoever opens the record is more than the signing key and outlives it:
everything sealed to the account in every app, its apps' sealed data and settings, and its
wallets could be derived from it; replacing the signing key takes none of that back. clpsi
overwrites its own copies of the private key and of the secret when it is done with the
record, and the sign-in and the vault process set their core-file limit to 0 before they hold
any of it.

`expires` should be a few minutes ahead. It limits how long a sealed record that was made but
not delivered (a tab left open, a text copied and not pasted) can still sign a terminal in: a
record past it is refused. The TERMINAL's clock judges it (the page's clock only wrote it), so
a terminal whose clock is far off refuses good records or takes old ones: the terminal says
"expired" in words, and the remedy is to start the sign-in again.

## Sealing

**The sealing** is HPKE (RFC 9180) in base mode with the suite of the RFC's own appendix A.3:
DHKEM(P-256, HKDF-SHA256), HKDF-SHA256 and AES-128-GCM (`kem_id` 0x0010, `kdf_id` 0x0001,
`aead_id` 0x0001), all of it in WebCrypto: `info = "psibase cli-login v2" || N` (the 16
bytes), no associated data, one message (sequence number 0). What is sent is `enc || ciphertext || tag`: the
page's ephemeral public key (65 bytes, uncompressed), then the AES-GCM output with its 16-byte
tag. A record sealed for another sign-in (another nonce) or another terminal does not open.

## Listener

**What the terminal's listener answers.** `POST /cli-login` with the form, and nothing else:
any other method or path (a GET, a favicon) gets 404 and does not count. No CORS headers, no
preflight: nothing fetches it. Every answer is a small complete HTML page with no script and no
outside resource, `Cache-Control: no-store`:

- a POST whose `n` is not this sign-in's nonce: 403, "This did not sign the terminal in. Look
  at the terminal…"; the terminal goes on waiting;
- the first POST with the right nonce is THE delivery. It opens the record, checks the
  version, the expiry, that `chain` is the network it is connected to and that `account` is
  the account this sign-in was started for (_the response is for the account X, and this
  sign-in was started for Y; nothing was signed in_), shows the account and the key type it
  received, and asks the node for a sign-in signed with the key, which is
  the check that the key is that account's key on chain. Only a key that passed is kept in
  the vault; one that did not is put aside and signs nothing. (The vault's passphrase is
  asked BEFORE the link is shown, so that a delivery never arrives with nowhere to go and the
  tab can be answered with the real verdict without waiting for somebody to type.)
  Then the tab is answered: "The terminal is signed in as `<account>` on `<network>`. You can
  close this tab." (both from the record it unsealed, never from the request), or the same
  "did not sign the terminal in" page; the terminal says why in words (expired; another
  network; another account; another version of the sign-in; not that account's key; not made
  for this sign-in);
- after that delivery nobody listens: a second POST is refused by the system.

## Paste fallback and expiry

**The paste** is a fallback, never offered up front: the waiting screen offers it after a
short while (20 s) or when the wait ran out or the terminal could not listen, on a screen of
its own that names the code and says what the text is (_this account's signing key and what
reads everything sealed to it, sealed for this terminal; paste it only here; anybody who asks you to send it to them is trying to
take the account; if a website, a message or a person gave you the link or the code, stop:
only a terminal you started yourself shows them_). It is the same record with the same checks. Whichever comes first, the
POST or the paste, is the one; the other then reaches nobody.

**Afterwards.** The one-time key is gone with the screen. Taking the terminal's SIGNING back
is replacing the account's active key in the browser; the terminal then says "this account's
key was replaced; sign in again". What it was given besides (the vault secret) is not taken back
by that: the terminal forgets it when the account is signed out there or its vault stops; see `APP-KEYS-DESIGN.md`, "Open, for the owner", revocation.
