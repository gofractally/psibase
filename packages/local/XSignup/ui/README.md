# The sign-up service's own pages

Signing up belongs to the node's sign-up service (gofractally/psibase#2390): how a node satisfies
itself about a new visitor is its own, on its own host, `x-signup.<network>`. These are the two
pages every node has to begin with:

- `index.html` ("how"): the ways this node offers. Reached as `/?app=<app>&path=<page in the app>`.
- `name.html`: the name, chosen after the provider has answered. Reached as `/name?ticket=<ticket>`.

From the name page the visitor goes to the vault's own page, which makes the passkey and the keys,
tells this service's `/finalise` the public keys, and takes the visitor to the app. Nothing of keys
passes through these pages.

They are plain files: no framework, no build step beyond a copy (`node build.mjs` writes `dist/`).
The routes they ask are listed in `~/task-contexts/safari-keys-and-sign-in/SIGNUP-CONTRACT.md`
("Browser side: first request"); the node serves `dist/` and those routes.
