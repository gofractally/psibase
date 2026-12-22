# Showing accounts and people

## An account name

Never display an account name as plain text. Use the same conventions in browsers and terminals for every account, including people, apps, custodians and the signed-in user:

- **Use one function or component per client type** to render account names. Never format them by hand.
- **Use one distinct style** and prefix each name with `@` (`@alice`). The `@` identifies the account even without colour.
- **Preserve the full name and case.** If the name does not fit, wrap it as a unit or expand the container. Never split it across lines.
- **Link to a destination when available.** An app's name opens its site (`https://<account>.<root>`); a trustee's "your account" opens its `/account`. Otherwise, use the same style without a link.
- **In approval prompts,** make the relevant account name stand out from the surrounding text and repeat it on the button.

Reserve this style for unique account names supplied by the program:

- Never scan text from users or other apps (such as memos or messages) for `@words`. Otherwise a memo could impersonate an account.
- A profile's display name is self-reported. Give it neither the `@` nor the account style.

In the plugin, store and compare accounts as numbers. Request the spelling only for user-facing text. A hashed name cannot be recovered from its number.

## A person

A profile is public and self-reported. A contact is a private name the signed-in user gives someone else. Show the first available name:

1. the contact name;
2. the profile name;
3. the account name, styled as above.

*Not built:* shared code for this fallback order.
