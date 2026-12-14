/**
 * AN ACCOUNT'S NAME, the one way this view shows one: with the `@` mark in
 * front (the sign that does not depend on colour), in one style, whole and
 * never broken across lines. It is for names the PROGRAM put there (who
 * sent a message, a member, who reacted), never for text somebody wrote: a
 * message is never scanned for `@words`. And never for a display name or a
 * nickname, which are ordinary words.
 *
 * (The tree has no shared component for this yet, as Forum's
 * components/account.tsx says: when it has, this file is that component's
 * one caller here.)
 */
export const Account = ({ name, className }: { name: string; className?: string }) => (
    <span data-account={name} className={className ? `account ${className}` : "account"}>
        @{name}
    </span>
);
