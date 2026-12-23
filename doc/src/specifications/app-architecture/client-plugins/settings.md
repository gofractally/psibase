# The user's preferences and an app's settings

[Client plugins](../client-plugins.md) / [Hosts and views](hosts.md)

Two things a page keeps for a person, and one rule for each (2026-12-10). The builder's side of
both is in `packages/user/Supervisor/DOCK-APPS.md`, sections 10 and 11.

**The user's preferences are the person's, and every page honours them.** They are chosen in one
place, the dock's Settings, per account: today `appearance` (`dark`, `auto`, `light`; `auto` is
the device's scheme, live). A later key is one more name in the same object. A page asks the
shared library (`preferences.current`, `preferences.scheme`, `preferences.subscribe`), in the
dock and at its own address; an app never sets them. The answer has no wait: the dock keeps the
preferences of the account in front in a cookie of the network's domain, which the page's first
script (`/common/preferences.js`) reads before the page is drawn, and it says them to each page
under its bar. The library then makes the page's ordinary questions of the device
(`prefers-color-scheme` in its style sheets, the shared theme's root class, `color-scheme`) come
out as the person chose, so a page written for the device with both palettes needs no code. The
cookie is the device's carrier and nothing else: any page of the network can write it, so it
holds nothing that matters to anybody's safety. Alternative not taken: a host call answered by
the supervisor's frame. It is the right owner of the answer on a device where the dock was never
opened (below), but its answer comes after the first picture, so it cannot be the only path.

**An app's settings for a user are a sealed file of the user's own.** `files.<network>/@<user>/
apps/<app>/<name>` (the folder `apps` of an account's files is kept for apps), sealed by the vault
with a key of that app's own for that account: the user's files are public, so the file is
ciphertext. **All encryption and decryption is done in the vault and the result passed back**: an
app sends bytes and gets sealed bytes, and the reverse; it never holds the key. The vault takes
the key from who asks (the app's origin, as the supervisor's host reports it) and binds the
account, the app and the name into what it seals. The key comes from the passkey (the vault
secret is `H(8, root, account)` since 2026-12-10), so the settings follow the account to every
device that has the passkey. Browser storage is the cache for the first picture, never the store
of record; the store is an interface (Files on the network now; a provider's store, or the
person's own local app, later). WHAT IS SEALED IS ONE TYPED PACKED RECORD the app declares with
psio, in its plugin's interface crate and again in its page: its first member is `v`, every
member after it is optional, and it declares its cap (the rules, once:
`rust/psibase_client_plugin/src/settings.rs`). The file is read with the id it has and written
only over what was read; the shared library's `openSettingsRecord` keeps what the person
changed as a change, puts it into what another writer wrote where its own write was not taken,
and tells the person after three writes that were each outrun. `get` at once from the device's
copy; one write after a burst of `set`s (a write is a transaction the user's fuel pays for); a
locked vault never holds the page up. Home's settings are kept so (2026-12-22). (The library's
first helper, `openSettings`, which kept a pjson document written whole, left with its last
caller, 2026-12-23; Chat's seed is no setting, and its file keeps its form through a helper of
Chat's own.) The
user-wide preferences above are Home's settings file (`@<user>/apps/home/preferences`): the dock
is where they are chosen and what tells every other page; no other app can read that file, by
design. In a terminal, where the dock has no view, the client shows a person's settings itself
([Terminal host](terminal.md), "A person's settings are the host's own screen too").

_Not built (the helper keeps the device's copy only until they are):_ the supervisor's call
that carries an app's bytes to the vault's `ks/seal` / `ks/open` and back (the app named by its
origin); a write of a user's file with no question per write (the design book's Files has a
grant of a tier and a quota per app, given once; the tree's service has none yet); the bridge for
an account's second passkey (the Vault's README); the supervisor answering the preferences from
Home's file on a device where the dock was never opened. The vault change itself is in the tree
and tested, and is on no chain yet.

See [cross-device preference sharing](work.md#engineering-tasks) for the open design question.
