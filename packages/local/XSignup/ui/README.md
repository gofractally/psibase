# The sign-up service's own pages

Signing up belongs to the node's sign-up service (gofractally/psibase#2390): how a node satisfies
itself about a new visitor is its own, on its own host, `x-signup.<network>`. A new account enters
by an invite (gofractally/psibase#2532): the service makes one, as an account its operator controls,
for a visitor a provider vouches for. These are its two pages:

- `index.html` ("how"): the ways this node offers and what its invite carries. Reached as `/`, or as
  `/?app=<app>&path=<page in the app>` (where "Not now" goes back to). With
  `&next=<app>/<page in the app>` (one percent-encoded value) it is told where the visitor was
  going: it gives that to `/begin`, the service keeps it with the ticket, and the new account's
  arrival at Home carries it (`/?welcome=<inviter>&invite=<id>&next=<app>/<page>`).
- `ready.html`: after the provider has answered. Reached as `/ready?ticket=<ticket>`. It makes the
  invite's key and the link's secret in the browser, tells the service's `/invite` the key's
  fingerprint and the key sealed under the secret, and goes to the invite's own address,
  `invite.<network>/i/<id>#<secret>`. The secret is never sent to the node.

From there the visitor accepts the invite as any invite is accepted: the name, the passkey, the keys
and the gift are the invite page's and the vault's. Nothing of an account's keys passes through
these pages.

They are plain files: no framework, no build step beyond a copy (`node build.mjs` writes `dist/`).
The routes they ask are listed in `~/task-contexts/safari-keys-and-sign-in/SIGNUP-CONTRACT.md`
("Browser side: first request"); the node serves `dist/` and those routes.
