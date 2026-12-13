# Key notes: the demonstration of key roots

Two tiny apps, `notes-x` and `notes-y`, built from one client plugin
(`plugin-core`), in which a note is sealed to an account's key IN THAT APP.
They exist to show, end to end and outside Chat, what
`packages/user/Vault/README.md` ("Key roots") and
`packages/user/KeyRoots/client-plugin/api/src/lib.rs` describe. They are NOT
part of a network's default set, are registered with no CMake rule, and
have no terminal view (a terminal's host answers `app_decap` and `app_sign`
"no such method": the terminal gets its roots at `cli-login`, which is not
built yet).

- `notes-x` keeps sealed notes on the chain (`post`, `inbox`).
- `notes-y` keeps nothing: it is the second app, whose key is another key.

`e2e/key-roots.mjs` is the walk (headless Chromium, two accounts made by the
automated sign-up, a second device): it imports `chat-lib.mjs`, the sign-up
automation kept beside the scratch chain
(`~/agents/app/forum-build/key-roots/notes/e2e`), and is run from there.
`e2e/listings` are the two store listings the dock needs to frame the apps
(`dock-add.sh`); `e2e/repack-site.py` puts a rebuilt Supervisor or Vault
page into a borrowed package, which is how they were installed on that
chain.
