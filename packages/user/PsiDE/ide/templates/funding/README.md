# Common Good

A direct-to-organizer PSI crowdfunding application for Psibase. The release uses @give, @give+1, and the Tokens wallet. PsiDE uses the compiled client plugin and services on the browser test chain. Test balances and receipts stay local. The standalone smoke test uses tests/adapter.ts and tests/preview.mjs as a separate simulated preview.

Design for the Home iframe. Home shows the app name, icon, network and signed-in account. Start with campaign controls. Show the organizer on the campaign, confirm the payer on the donation review and keep simulated account switching inside the local preview.

Run Test UI in PsiDE for the scripted Home workflow in tests/home.json. Alice creates a campaign, Bob declines and then approves a payment in Wallet, Bob checks his receipt, and Alice closes the campaign. Keep tests/ui.json for the simulated preview. Run `node --test tests/*.test.mjs` for the preview model. Check service installation, the token issuer, precision and app registration on a test network before a real release. Site deployment alone does not install services. Public campaign content and donation records are visible to network readers.

## Queries and changes

Use the generated binary PQL requests in `ui/queries`. Each `desk` window is
newest first with at most 64 results. For the next page, use the last ID as the
exclusive `before` cursor. Zero starts at the newest record. Pass `mine:true`
to select the signed-in owner's campaigns or donor's receipts. The query
service takes the identity from the authenticated request. These are public
records. The filters only control which records appear in each view.

- Discover and My campaigns select summaries. The owner index and the
  donor index seek to the requested window directly.
- Receipts select donations. A link uses `desk(id:1)` to find its campaign
  even when it no longer appears in the newest results. Previously seen
  titles are cached per session. Unseen campaigns use their ID as a label.
- The detail view reads the immutable body separately with `story(id:1)`.
  A change to an amount or status never sends the story again.
- The creation form needs only the signed-in user and PSI precision.

Each live request follows one cursor or one story. Use separate live requests
for independent views. Created events carry a summary, donation events carry
the receipt and totals, and close events carry the campaign ID. The plugin
updates the selected rows and suppresses byte-identical answers. A guest
receives a snapshot. Switching accounts discards the old subscription.

## Existing deployments

This template is for fresh installations. The earlier storage layout used
table 0 for full campaigns and table 1 for receipts. This version reserves
those slots and uses tables 2, 3 and 4 for campaign summaries, stories and
indexed receipts. It refuses old campaign data before accepting writes or
serving PQL. There is no automatic migration.

Before upgrading an existing installation, migrate in a separate, reviewed
step on an isolated ledger copy. Preserve campaign IDs and owners, split
stories by campaign ID, preserve receipt IDs, donors and transaction hashes,
and rebuild both secondary indexes on receipts and the owner index on
campaigns. Verify ordering, amounts, closed status and transaction uniqueness
before retiring the original rows. Upgrade the service, query service,
plugin and frontend together. Older clients that read `campaigns.story`
need the separate story query and the new event schema.
