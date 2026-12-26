# Asking the user

[Client plugins](../client-plugins.md) / [Transactions](transactions.md)

- **The user's own app acting on its own service asks nothing.** Being signed in means the
  host can have the vault sign.
- **A request about another app's data is shown by the app that owns the data, in its own
  view**, as with OAuth (only Google can explain what Slack is asking of Google Docs). The
  owning plugin saves the request in a persistent table and has the broker bring its own
  app's view forward; that view explains and takes the answer; the caller then gets the data
  and the permission is remembered and can be revoked there. The host's frame (in a terminal,
  drawn in a colour no view may use; in a browser, the address bar) says who asked and which
  app the user is now in. _Why saved:_ in a browser this is a page navigation, and nothing in
  memory may be assumed to survive it.
- **Under the dock, the owning app's approval page is put on top and the call is held.** (The
  owner, 2026-12-08: "in root home.app then home just loads token iframe on top and there are
  no redirects through bridge and back.") A request made on a docked page's channel is one for
  which another app's view CAN be shown: the supervisor tells the dock whose plugin asks and
  that plugin's id for its record, and holds the caller. The dock puts that app's own approval
  page in a slot of its own; the address is the dock's (the app from the supervisor's word, a
  fixed path, the id, the dock's account) and the dock draws only the bar over it. When the
  owning plugin says the decision is made the page comes down and the call is answered. If the
  person closes it, the supervisor only relays the close to the owning plugin and keeps no
  decision of its own: the call that waited is answered with that PLUGIN's own refusal. One at
  a time. Nobody navigates. (`Supervisor/ui/src/host/host.ts:1344-1361` at `243cf76d99`, with
  `dock-present` sent at `:1359`; the release at `:1421-1430`; the close at `:607-617`.)
- **For a page on a host of its own in a browser, a request made for another app's page
  comes back to that page, with its id.** (This was "in a browser ... always"; it is narrowed
  by the dock, above; `host.ts:1362-1384` at `243cf76d99`.) The user is looking at the asking
  app's tab, and a page cannot bring another app's page to the front. So there `present`, asked while serving a chain of requests that
  ANOTHER app's page started (the broker's stamp of the origin is not the plugin's own app),
  is never a presentation, whether or not a page of the asked app happens to be open: the
  broker records nothing and holds nothing for it, by any answer of the host or none
  (`Broker::set_presents_own_only`, which `supervisor.wasm` sets), the plugin hears at once
  that its view was not shown, and its `needs-user` with the id is the asking page's answer
  at once. The asking page then sends the user to the asked app's own page with that id.
  Open pages of the asked app are TOLD that a request waits, as a HINT: an event of the
  host's own (`host:request-waiting`, a name no plugin's event is passed on under) carrying
  the asked plugin's own route, the id, and who asked as the broker stamped it; no text,
  title or address of the asker's. A page may say so ("a request from shop is waiting"); it
  is not `present`, and **a page that navigates on a hint has let another app steer the
  user's wallet**. Bringing a view to the front from another app's page is not built. A
  chain the asked app's OWN page started is a real presentation there as everywhere: held
  until `dismiss`. The terminal presents across apps (it can bring a view to the front). A
  plugin does not know which host it is under: the difference is only in what `present`
  answers.
- **A plugin awaits `present` before it refuses its caller.** Then the refusal is sent
  knowing whether a view is being shown. **Nothing is replayed without a decision.** A
  presentation the HOST ends with nothing decided (the view could not be shown: the browser's
  glue says so when the host answers `present` with an error, the terminal when nobody is
  there; or, in the terminal, the user left the view or the terminal is gone) delivers
  NOTHING to the plugin again (`Broker::presentation_undecided`): a refusal sent afterwards
  is the caller's answer at once, and one that was parked is released to the caller as the
  plugin sent it, once. The call is delivered once more in ONE case: the plugin's own
  `dismiss`, which says a decision was made, so that its answer now is another (the data, or
  `declined`).
- **`host.ask` is only for the host's own questions**, such as the vault's passphrase.
- **While the user decides, no caller's clock runs.** The broker holds the request that needs
  the decision, and tells its requester and every requester up the chain (to the view that
  started it) that their own waits are not timed meanwhile (`held`); when the decision is
  made each is a request between modules again, timed from then.

## Who owns a standing permission

The host stores the app's rows, but only the plugin interprets the grant.
See [standing permissions](signing.md#standing-permissions) for the signing decision
and [browser consent](browser-status.md#consent) for the remaining limits.
