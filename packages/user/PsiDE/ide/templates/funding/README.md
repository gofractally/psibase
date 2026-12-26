# Common Good

A direct-to-organizer PSI crowdfunding application for Psibase. The release uses @give, @give+1, and the Tokens wallet. The editor substitutes tests/adapter.ts and tests/preview.mjs in a sandbox. Its test balances and receipts are local. The production entry uses a live plugin and does not fall back to these fixtures.

Design for the Home iframe. Home shows the app name, icon, network and signed-in account. Start with campaign controls. Show the organizer on the campaign, confirm the payer on the donation review and keep simulated account switching inside the local preview.

Run Test UI in PsiDE and run `node --test tests/*.test.mjs` for the preview model. Check service installation, the token issuer, precision and app registration on a test network before a real release. Site deployment alone does not install services. Public campaign content and donation records are visible to network readers.
