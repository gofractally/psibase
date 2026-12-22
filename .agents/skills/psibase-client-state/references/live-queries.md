# Live queries

A view declares what it needs by opening queries against its plugin's schema. The plugin decides when to answer again. Keep it independent of widgets and the kind of view attached.

## An answer

| Field | Meaning |
|---|---|
| Block | The block whose state the answer reflects. |
| Pending flag | The answer includes a user operation the chain has yet to confirm. |
| Live status (`followed`) | True: the node sends events to the plugin, so other users' changes arrive automatically. False: the answer reflects the last action or navigation. |
| Result | The packed data the query selects. |

## In the plugin

- **Declare the live query:** `fn live(query: Vec<u8>) -> Live;` Export both the plugin and any calling Rust module with `contract: 2`. Otherwise the client accepts only one answer.
- **Serve updates** with `live::serve` and call `signal.notify_all()` on changes. The plugin evaluates the query immediately and after each notification. It sends the first answer and any subsequent answer whose packed bytes differ from the last one sent.
- **Never block.** Use asynchronous Rust. On each call, event or reply, update state, queue outgoing messages with the broker and return immediately. Each reply arrives in a separate call.
- **Apply pending operations optimistically.** On an intent, record the operation alongside the picture. Apply it to open query results and mark them pending. When the chain confirms or refuses the operation, or it expires, remove it and answer again. Discard pending operations on reload.
- **When the node lacks capacity** (`followed` is false), read when the query opens and once after the user's own change takes effect. The view may indicate that it is not live.
- **Resubscribe immediately whenever a subscription ends.** The host decides when to contact the node.

## Preparing queries

Prepare queries at build time. Views never run query text, parsers or compilers.

- **Page:** put each query in `ui/src/queries/<name>.graphql` and register the page with `psibase_page_queries` in `web-apps.cmake`. The build generates a typed query for each file.
- **Rust view or plugin:** use psio's `pql_query!` against the target plugin's compiled schema. A schema mismatch fails the build.

## In a page

- Open the query on the app's own plugin with `clientPlugin().live`. Pass the prepared bytes, an answer handler and an optional end handler. Call the returned function to stop the query.
- In React, call `useLiveQuery` to open the query, render each answer and stop the query on unmount. *Not built:* a shared hook. See AppStore for a local implementation.
- Never route chain data through a query-caching library, fetch, timer or event listener.

## In a terminal view or another plugin

- Call `live::watch` with the app, prepared bytes and an answer handler. Keep the returned handle while displaying the answer. Dropping it stops the query.
- Write the terminal view in Rust with ratatui in `cli-view/`. Open the same queries as the page.

## Limits

| Limit | Value |
|---|---|
| A query | 64 KiB |
| An answer | 8 MiB |
| Queries open in one page | 64 |
