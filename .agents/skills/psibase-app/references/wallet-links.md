# Links between the wallet and an app that holds funds

A **trustee** is an app that holds tokens for users, such as an exchange or bridge. Use fixed addresses so the trustee and wallet can link to each other without knowing each other's page structure.

| Address | What it shows |
|---|---|
| `https://<trustee>.<root>/account[?token=<id>]` | The signed-in user's accounts and history in the trustee's own terms. Every trustee serves this page. |
| `https://<wallet>.<root>/token/<id>/<trustee>/<type>[/<tag>]` | The wallet's view of one such account, including its balance and movements. *Not built.* |
| `https://<wallet>.<root>/deposit?…` and `/withdraw?…` | A plain link specifying what to move. It has no request record, so the wallet shows its caution. |

If the app can make the request through the supervisor, use [asking-another-app.md](asking-another-app.md) instead of linking to `/deposit` or `/withdraw`.

*Not built:* The trustee's client plugin must expose `account_kinds()` to everyone. Return each account type paired with its name. The wallet shows the type name below the app's account name in text no larger than the account name.

## A user's own named accounts

Users can keep tokens in named accounts alongside the main balance. Store the name only as the tag in the ledger address. This makes the name available on a new device.

Use 1 to 16 bytes of UTF-8 with trailing zero-byte padding. Allow only printable characters, with no embedded zero bytes or leading or trailing spaces. Compare tags exactly. Display invalid tags as hex.
