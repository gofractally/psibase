# Designing an app's plugin and query interface

Publish two schemas per app: one for the query service's data and one for the client plugin's entire interface.

- **Schema roots.** Queries expose live reads, mutations express intents and subscriptions carry events from the plugin to its views. *Not built:* the mutation and subscription roots. For now, implement intents as plugin methods.
- **Intents** add actions from the plugin's own service to a transaction. For its own view, the plugin opens and submits the transaction. For another app's plugin, it adds to the caller's open transaction.
- **Queries never prompt.** Check for an existing permission with a query. Request permission or payment with a mutation. Include what you need and why, or the invoice, so the user can decide.
- **Describe each plugin field's source:** the query service, a derived value or another app's plugin. For another app's data, expose the field in your own schema. Your plugin, never your view, calls the other plugin or opens a live query against it.
- **Declare who may call each field:** the app's own view, another app or anyone. Today the plugin checks access. Whether the plugin or the broker should do this is an open design question, so [leave existing checks as they are](host-and-broker.md).
- **Provide a capped list form for every lookup by key.** Return results in request order, with null at each missing key's position. Batch lookups in other plugins the same way: one request for a page's distinct accounts.
- **Use a connection for every list** and cap the page size. Use the list's typed key as the cursor, never text.
- **Use doc comments as schema descriptions.** Make the schema test fail if any public type or field lacks one, as in AppStore's client plugin.
