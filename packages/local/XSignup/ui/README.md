# The sign-up service's own page

Signing up belongs to the node's sign-up service (gofractally/psibase#2390): how a host satisfies
itself about a new visitor is its own, on its own host, `x-signup.<network>`. A new account enters
by an invitation (gofractally/psibase#2532): the host signs one, of the invite service its operator
named, for a visitor a provider vouches for. The service has one page:

- `index.html` with `how.js` ("how"): the ways this host offers. Reached as `/`, or as
  `/?app=<app>&path=<page in the app>` (where "Not now" goes back to). Where the host is closed, it
  says so and shows the reason `/status` gives (`why`).

The visitor chooses a way, and the provider sends the browser back to `/ready?ticket=<ticket>`,
which is no page: it redirects to Home with the app of the invite service the operator named
(`invite_service` in the configuration), `home.<network>/@<service>/i/new#host=<value>`, or back to
the first page with `provider_error=<code>`, which the first page says in words
(`providerErrorWords`, `common.js`). From there on everything is the invite service's app's: it
makes the temporary key, asks this host's `POST /invite` for the signed invitation, and redeems
it. Nothing of an account's keys passes through this page.

The files are plain: no framework, no build step beyond a copy (`node build.mjs` writes `dist/`).
The service serves them itself (`CMakeLists.txt` writes their text into its code); the routes they
ask are in `include/services/local/XSignup.hpp`. `node --test test/` runs the test of the words.
