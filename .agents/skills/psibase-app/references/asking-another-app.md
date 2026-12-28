# Asking another app for something

Use the same flow for every cross-app request, including payments, private reads and permissions.

- **`A`** is the asking app, such as an exchange.
- **`O`** is the owning app, such as the wallet that manages the user's balances and the rules for those balances.
- **The supervisor** (the broker) carries every message and stamps it with the sender and origin (the app whose view started the call chain).

Apply three rules:

1. **Nobody but `O` asks about `O`'s actions.** `O`'s view requests permission and `O`'s plugin holds it. The supervisor and Home switch to `O`'s view and identify the app, but never ask for approval themselves.
2. **Use one transaction.** Both plugins add to the same transaction so the transfer and what it pays for succeed or fail together. Neither app sees the whole transaction. Get permission first. Never hold funds between button presses.
3. **Each plugin builds only its own service's actions.** `A` sends a message to `O`'s plugin and never builds `O`'s action.

## The flow

1. **`A` asks.** `A`'s plugin sends an exact request to `O`'s plugin. For a payment, specify the token, amount, destination and optionally a standing permission.
2. **`O` checks permission** for this user and the asking app identified by the stamp. If a permission covers the request, go straight to step 7. Otherwise, `O`'s plugin records the request under a new one-time id, awaits `host::present`, then returns `needs-user` with the id. It adds nothing yet.
3. **Handle `needs-user` according to the host.** This refusal means the user has yet to decide.
   - **Home's dock (default) or terminal:** the supervisor holds `A`'s call open while the user decides.
   - **`A`'s page on its own host:** `A` receives the refusal immediately. Preserve the user's input, explain what happens next and show one button that passes the result of `needsUser(error)` to `plugin.proceed`. The supervisor supplies the destination.
4. **Show `O`'s approval view.** The dock overlays it without navigating either page. In the terminal, the supervisor brings it to the front. On a standalone page, the button takes the user there.
5. **Record the decision.** `O`'s view looks up the id through its plugin and shows who is asking (from the stamp) and exactly what `A` requested. The user can approve once, grant standing permission with limits they choose or decline. `O`'s plugin saves the decision. If the user closes the overlay or leaves the terminal view without deciding, the call ends with the original `needs-user` refusal.
6. **Return to `A`.** `O`'s plugin calls `host::dismiss`, then `host::dismiss_to` with the asking app and return path from the record.
   - **Dock or terminal:** the supervisor restores `A`'s view and delivers the held call to `O`'s plugin again. `A` does not repeat the request.
   - **Standalone page:** the supervisor directs `O`'s page back to `A`. On return, `A` repeats the exact request.
7. **Complete the transaction.** `O`'s plugin applies the existing permission or the recorded decision. On a decline it answers no and `A` stops. On approval, `O`'s plugin adds its action once to `A`'s transaction and answers yes. `A` then adds its own action and submits.

In browsers, serve `https://<O>.<root>/approve.html?request=<id>&user=<account>` as a small, separate document. Keep `.html`: a path without a dot serves the app's single page.

Navigate between apps only on the supervisor's instructions. Never use an address supplied by another page or plugin. Open pages of `O` may receive `host:request-waiting`. Treat it as a display hint only, never as a navigation instruction.

## Requests and permissions

### Request record

- Identify the asking app from the supervisor's stamp, never from an argument, URL or page claim.
- When creating the request, store the asking app, user, exact request, whether the app requested standing permission, return path and timestamp. The return path must point to `A`'s own origin.
- Use a random id (at least 128 bits). Bind it to the chain, user and asking app. Make it single-use and short-lived. It identifies a record on this device and grants nothing.
- Put only the id and user hint in the URL. On return, include at most an additional hint such as a decline status. Read amounts, tokens, names and the return path from the record. `A` learns the outcome from the call in step 7, not the URL.
- Expire pending requests and cap their number per asking app.

### Decision

- **One-time approval:** only the exact recorded request can use it, and that request consumes it.
- **Standing permission:** scope it to the asking app, action kind, token and destination. Set limits per transaction, in total or per period, with an end date. The user chooses the terms in `O`'s view regardless of what `A` requested and can view and revoke the permission in `O`'s settings.
- Store each standing permission as a row in `O`'s plugin. The plugin reads and writes saved state through the host but decides each request itself. The host keeps no permission record of its own.
- **Decline:** applies only to that request. Once `A` receives the decline, it must not retry automatically.

### Adding an approved action

- `O`'s plugin calls `add_allowed` only immediately after consuming a one-time approval or counting the request against a standing permission. Specify which permission applied. List each call site in `rust/psibase_broker/tests/allowed_sites.rs`.
- The host signs without prompting when the opening app's own view started the transaction and each other app's plugin added its actions with approval.
- If a joining plugin uses plain `add`, the terminal prompts for confirmation and the browser refuses the action.
- An action of an account-control service (`accounts` and the service it fronts, the `auth-` services, `staged-tx`, `packages`, `transact`, `key-roots`) is approved in a page of its owning app and never on a confirmation: the broker refuses a transaction that would be prompted for and holds one, in the terminal and the browser alike.

### Refusing a caller

Before a method reads or reveals the user's own data, check the stamped sender and origin. Give every unauthorized caller the same refusal regardless of what the answer would have been.

## When `O` is open as someone else

Each app has its own sign-in. Reaching `O`'s view does not establish identity. Only the user who made the request may see or decide it.

Treat `user=<account>` in the URL as a hint. In `O`'s view, validate the account name's syntax and compare it with the signed-in account:

| `O` is open as | What `O` does |
|---|---|
| The same user | Continue. |
| Someone else or nobody; the named account is connected to `O` on this device | Explain which account made the request and which is signed in. Switch only when the user presses the button. |
| Someone else or nobody; the named account is not connected | Offer normal sign-in without showing the name. A link must not make `O` appear to recognize an account. |

After a switch, use only the new user's record. If none exists, reveal nothing about the request or whose it might be. If the user declines to switch, leave the request undecided.

The URL includes the name because browsers may isolate the supervisor frame's storage by app. The terminal has one user per session, so no switch is needed.

## A request with no record

If the id is missing, unknown, used, expired or another user's, `O` shows this caution instead: "Read the name before you deposit: `<name>`. Anyone can make an account with a name close to one you know." With a valid record, the supervisor's stamp identifies the request and no caution is needed.

## Attaching a proof

When only `O` can vouch for evidence `A` needs (such as the relay's proof of a message from another chain), `A` passes its open transaction to `O`'s plugin. `O` attaches the evidence for its own package's verify service and returns the data `A` must include in its own action.

Evidence adds no action and needs no confirmation. A transaction can combine evidence with another app's action only if that app used `add_allowed`. If the action still needs confirmation, the combination is refused.

## Not built

Report any dependency on these gaps. Never substitute a link carrying amounts for the request flow.

- In Safari, when `A` runs on its own host, a permission saved under `O`'s page is unavailable under `A`'s page. The dock should work in Safari, but this is unconfirmed.
- In a browser, submitting a transaction returns an empty transaction id.
- Outside the dock, `A`'s page cannot bring an already open page of `O` to the front.
