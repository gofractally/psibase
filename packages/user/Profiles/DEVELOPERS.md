# Integrating Profile · @profiles

Use the [Profiles plugin](client-plugin/api/src/lib.rs) to display names, pictures and short biographies. A display name is descriptive. Keep the actual account visible for identity-sensitive choices. The [query service](query-service/src/lib.rs) also exposes public profile information. A user’s preference about which apps may use the plugin does not make published data confidential.

## Show a page of people

Have your app’s plugin on its own page prepare this selection against [schema.bin](client-plugin/api/schema.bin) using the [field descriptions](client-plugin/api/schema.graphql).

```graphql
query {
  permission(what: "profiles") { state }
  profiles(accounts: ["alice", "bob"]) {
    account displayName picture pictureBlock
  }
}
```

Send the prepared bytes to `live` and decode each answer with the generated reader. This read never opens a permission dialog. The permission field reports `none`, `asked`, `granted` or `declined`. A protected field can be null with a field error while the permission field succeeds. Show account names until profile data is available.

If the person chooses to enable profile pictures, request permission explicitly in your plugin. This example runs inside an asynchronous method.

```rust
use profiles_client_api as profiles;
use psibase_client_plugin::Remote;

let directory = profiles::api::Proxy(Remote::new(profiles::SERVICE));
directory.request_permission(
    profiles::what::PROFILES.to_string(),
    "Show names and pictures beside campaign contributors".to_string(),
).await?;
```

Keep the reason within 200 characters. Pass `needs-user` to the host so Profiles can show its own decision screen. A declined request is remembered. Continue with account names. The open query updates after a decision. Clear profile data on revocation and close subscriptions when switching accounts.

- Send at most 200 accounts per selection. The stream returns the full selection in order when any requested profile changes. A missing profile has a null entry. Reload a picture when `pictureBlock` changes, even if its path is unchanged.
- For a one-time lookup, `profile(account)` or `profiles(accounts)` may ask for permission. The batch method returns an account with empty details for missing profiles. Its return shape differs from the live selection.
- The user’s own editor, permission list and pending requests belong to the Profiles view. See [the field access rules](client-plugin/api/src/live.rs) and [Contacts’ caller](../Contacts/client-plugin/src/lib.rs).

## Package and listing

The [package](Cargo.toml) currently serves pages through Sites. [Listing assets](listing/appstore/listing.md) exist in the source tree. The [service manifest](service/Cargo.toml) leaves them out of the installed site, so this package does not register a store listing. A migration to Files would need to preserve avatar delivery and the Home frame policy. The [App Store package](../AppStore/Cargo.toml) depends on Profiles, so its own scripts would handle registration.
