import { cn } from "@shared/lib/utils";

/**
 * AN ACCOUNT'S NAME, the one way this view shows one: with the `@` mark in
 * front (the sign that does not depend on colour), in one style, whole and
 * never broken across lines. It is for names the PROGRAM put there (a
 * post's author, a member, a mention the post carries), never for text
 * somebody wrote; and never for a display name, which is an account's own
 * claim about itself and is drawn as ordinary words.
 *
 * (The tree has no shared component for this yet: when it has, this file
 * is that component's one caller.)
 */
export const Account = ({ name, className }: { name: string; className?: string }) => (
    <span data-account={name} className={cn("text-link whitespace-nowrap font-mono text-[0.86em]", className)}>
        @{name}
    </span>
);
