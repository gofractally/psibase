# Working on Common Good

Read `pside.json`, `psibase.json` and `pside.lock` before editing. The Cargo profile binds the service to `give` and its query account to `give+1`. Keep package names and dependency manifests fixed. Changing accounts or dependencies requires an SDK profile update.

- Design for the Home iframe. Home shows the network, app icon, app name and signed-in Psibase account. Start with the task and its controls. Do not repeat these identities in a header, sidebar or badge. Keep recipients, linked external accounts and approval details visible where they matter.
- Put authoritative rules in `services/give.rs`. Verify the sender, ownership, allowed transitions, token identity, integer quantities and payment effects on the service. Treat the browser, cached data and request parameters as untrusted.
- Keep public reads bounded and return only public fields. Prepare PQL from `ui/queries` against the generated LiveQuery schema. Dispose of subscriptions on account changes.
- Send writes through the client plugin. Preserve the token owner's approval flow. Never request, store or embed keys.
- Keep generated schemas and Wasm outside this tree. Build with the pinned SDK and verify the release against its source snapshot. Check the preview and test real service behavior separately using disposable accounts.
- Review the target, permissions, listing, terms and all source files before anyone publishes. A local preview or verified build alone gives no assurance about the safety of funds.
- Keep summaries, immutable stories, personal receipts and session metadata in separate prepared selections. Seek the owner's or donor's index before limiting a page. Retain the exclusive cursor and lookup by campaign ID. Test older records beyond the first 64.
- Fold confirmed events into the selected rows. Skip unrelated changes and byte-identical answers. Keep story bodies out of event payloads and summary writes. Do not put encoded documents, JSON envelopes or Base64 media in action arguments or PQL results.
- Preserve storage indices. Read the existing-deployments section of README.md before considering an upgrade with old data. An older installation needs a separate migration.
