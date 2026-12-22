# Designing a service's events

Design queries and events together. For each query field, list every action that can change it, including changes to settings, creation or deletion of empty records and one-time configuration. Each action must emit an event that tells the plugin how to update every affected field.

## UI or history

Use a history event for changes a user might look up later. Otherwise, use a UI event.

| | History event | UI event |
|---|---|---|
| Purpose | Records a user-visible action, such as a transfer, mint or offer | Keeps an open query current, for example with new totals or a changed setting |
| Stored | Yes | Never. Only live connections receive it |
| Readers | May have none. A later query decides who can see it | Must have at least one. An event that reaches nobody is a service error |

- Everything a UI event reports must already be queryable from a table. No feature, recovery path or test fixture may depend on stored UI events.
- History events without readers are not streamed. If a live query reflects such a change, report it in a streamed event too.
- Across both kinds of event, report each change visible to a query exactly once per reader.

## What an event says

- **Identify the record by its full key** (for example, account, token, sub-account and counterparty). Include the new value or exact change so the plugin can update the picture without another read.
- **Describe a small operation.** A single transfer can tell the plugin how to update several rows.
- **Use typed fields.** Keep amounts in their stored integer type. Give flags, names and ids their own fields. Never put data the plugin acts on in a memo or sentence.
- **Use one type per kind of change.** Distinguish changes to different records by type, not by a string naming the action.
- **Preserve state-change order.** Applying events one at a time must never produce a state the service did not enter, such as a negative balance.
- **Emit sparingly.** Each event costs time on the service's main thread. Emit it as the change happens. The system appends it directly to the stream, so buffering it in the service adds a copy.

Queries may read only what events report. For a field from another service, document the dependency on that service's events next to the field, or store the value in your own table and emit your own event. No field may depend on the query's time or block.

## Who may read it

Treat chain data as private unless the API makes it public. Send public changes, such as every profile update, to everyone. Otherwise, name up to 64 accounts as the audience. Treat larger sets as groups.

- **Match the audience to query access.** Name exactly the accounts whose query results change. For example, send an authentication change to the affected account. Omitting a reader leaves its page stale. Adding one discloses data the query would withhold. Never default a missing audience to public.
- **Group changes by reader.** List who may read each table, or each field if access varies within a row. Emit one event per group with only that group's data. For a burn, send the amount privately to the account and the new supply totals publicly.
- **Share only data every recipient may see.** Both parties to a transfer can receive one event with the amount. Omit the new balances, since each is private to one reader.
- **Prevent double counting.** A reader must be able to apply both the private and public events from the same action.
- **Initialize new readers.** When an action grants access to a private row, send its current values to the new account alone. For example, a first token balance may grant access to holder-only token details. Use absolute values so duplicate delivery is harmless. For public rows, the plugin fetches the row when it first sees the id.
- **For a private row with too many readers to name, send an opaque public notice.** Give it a distinct type and include only the id of the row to fetch again. The query checks access. This is the only event that forces a re-read, and every interested plugin must re-read. Use it only for rare changes, such as a token's flags or icon.

## How events arrive

- Use the existing subscription mechanism. Select by service, event type and audience, never by a key inside the event. Give frequent public changes their own small types.
- Subscribe only to the plugin's own service. For another service's state, ask that app's plugin.
- Each answer identifies its block. Apply only events from later blocks. Events within a block arrive in emission order.
- The fold ignores events for data the picture does not hold and never queries the node.

## Limits

- A service can declare up to **56 event types** across all kinds. Declare UI events in one enum under `#[psibase::ui_events]`. Keep only declarations in that crate. Put the fold in the plugin's crate so the service's wasm includes no plugin-only code.
- Limit each event's data to **2,048 bytes**. Bound text fields with `psio::pssz::BoundedString<N>` and assert the whole event's bound at compile time, as in Profiles.
