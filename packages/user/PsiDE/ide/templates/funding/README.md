# Common Good

A direct-to-organizer PSI crowdfunding application for Psibase. The release uses @give, @give+1, and the Tokens wallet. The editor substitutes tests/adapter.ts and tests/preview.mjs in a sandbox. Its test balances and receipts are local. The production entry uses a live plugin and does not fall back to these fixtures.

Run Test UI in PsiDE and run `node --test tests/*.test.mjs` for the preview model. Check service installation, the token issuer, precision and app registration on a test network before a real release. Site deployment alone does not install services. Public campaign content and donation records are visible to network readers.
