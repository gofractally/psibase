# Key notes: the demonstration of key roots

Two tiny apps, `notes-x` and `notes-y`, built from one client plugin
(`plugin-core`), in which a note is sealed to an account's key IN THAT APP.
They exist to show, end to end and outside Chat, what
`packages/user/Vault/README.md` ("Key roots") and
`packages/user/KeyRoots/client-plugin/api/src/lib.rs` describe. They are NOT
part of a network's default set and are registered with no CMake rule.

`cli-view` is their terminal view (one module, `/cli/cli.wasm` of both
sites): the user's key in the app, a note to seal, the notes opened. In a
terminal the plugin's `app_decap` and `app_sign` are answered by clpsi's
vault process, which has the account's key roots where the terminal was
signed in through the browser (`rust/psibase_vault/src/roots.rs`,
`packages/user/Vault/README.md`, "Key roots in a terminal").

- `notes-x` keeps sealed notes on the chain (`post`, `inbox`).
- `notes-y` keeps nothing: it is the second app, whose key is another key.

NOTHING IS PUBLISHED BY A PRESS, and nothing unasked: an account's keys (and
its two older key roots, which signing still reads) ride the first ordinary
transaction the person makes, as actions the supervisor's host adds to it
(`packages/user/KeyRoots/APP-KEYS-DESIGN.md`, section 6A;
`packages/user/Vault/README.md`, "Who publishes the roots"). An account that
has done nothing yet is answered "has published no key" here.

`e2e/key-roots.mjs` is the walk (headless Chromium, two accounts made by the
automated sign-up, a second device): it imports `chat-lib.mjs`, the sign-up
automation kept beside the scratch chain
(`~/agents/app/forum-build/key-roots/notes/e2e`), and is run from there.
`e2e/key-roots-terminal.mjs <alice> <bob>` follows it with the two accounts
it printed: bob signs a terminal in through the browser (clpsi's own
sign-in screen, headless; the Vault's page with bob's passkey), and clpsi
reads the note alice sealed in the browser, in a call and in the terminal
view; a note and a signature made in the terminal are checked in the
browser. It needs `CLPSI` (the client) and `CLPSI_VAULT_WASM`.
`e2e/listings` are the two store listings the dock needs to frame the apps
(`dock-add.sh`); `e2e/repack-site.py` puts a rebuilt Supervisor or Vault
page into a borrowed package, which is how they were installed on that
chain.
