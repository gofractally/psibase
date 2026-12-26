# Integrating Contacts · @contacts

The [Contacts plugin](client-plugin/src/lib.rs) keeps nicknames and notes in storage scoped to this user and device. The [service](service/src/lib.rs) serves the site and answers `exists(account)`. It has no address book to query. An exported contacts file is readable by anyone with a copy.

## Let the user select a recipient

For a single account, open the picker from your own app’s plugin. Contacts shows its own UI. The caller receives the selected account name.

```rust
use contacts_client_api as contacts;
use psibase_client_plugin::Remote;

let book = contacts::api::Proxy(Remote::new(contacts::SERVICE).timeout(0));
let recipient = book.pick().await?;
```

This fragment runs in an asynchronous plugin method. Return `needs-user` to the host while a choice is pending and respect `declined` when the person cancels. Show the selected account before sending anything. Selection grants no authority to transfer funds.

## Support nickname lookup

- While typing, use `resolve_allowed()` to check the calling app’s permission silently. If unavailable, keep ordinary account entry usable.
- After an explicit request to look up a name, call `resolve(text)`. Contacts can present the permission request. It checks for an exact contact account, then a case-insensitive nickname, then an existing network account. A successful call may return no match.
- Use `suggest(account, nickname, back)` to propose adding an account. Contacts lets the user edit the nickname or decline. Supply an empty return path or a path on the asking app’s site. A true result can also mean the contact already existed.

The person can revoke lookup access. Handle a changed permission between the check and the lookup. [Chat’s plugin](../Chat/client-plugin/src/lib.rs) shows how to keep typing separate from a user-initiated request.

## LiveQuery and publishing

Only Contacts’ own view can open its `live` stream. Prepare selections with [schema.bin](client-plugin/api/schema.bin) and [schema.graphql](client-plugin/api/schema.graphql). For example, the Contacts view can display a single contact with this selection.

```graphql
query {
  contact(account: "alice") { account nickname note }
}
```

Decode the initial answer and subsequent changes with the generated reader. Close the subscription and clear local results on account changes. Showing public names and pictures needs a separate Profiles permission. Other apps use [the narrow plugin methods](client-plugin/api/src/lib.rs) above.

The [package](Cargo.toml) depends on App Store. The [service manifest](service/Cargo.toml) ships the [listing](listing/appstore/listing.md) in Files and calls `listIfReady` for `/site` on install and boot. Keep those two calls synchronized with [profile.json](listing/profile.json).
