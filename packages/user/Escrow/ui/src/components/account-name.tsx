import { siblingUrl } from "@psibase/common-lib";

/**
 * AN ACCOUNT'S NAME, the one way this app shows one: with the `@` mark in
 * front, in one style, whole and never broken across lines. It is for
 * names the program put there (a ticket's parties, the signed-in account),
 * never for text somebody wrote. `site`: the name is an app's, and links
 * to its site.
 *
 * (The tree has no shared component for this yet: when it has, this file
 * is that component's one caller.)
 */
export const AccountName = ({
    name,
    site = false,
    you = false,
}: {
    name: string;
    site?: boolean;
    /** The signed-in account: said after the name. */
    you?: boolean;
}) => {
    const text = (
        <span
            data-account={name}
            className="text-foreground whitespace-nowrap font-mono text-[0.95em] font-semibold"
        >
            @{name}
        </span>
    );
    return (
        <span className="whitespace-nowrap">
            {site ? (
                <a
                    href={siblingUrl(null, name, "/")}
                    className="underline-offset-2 hover:underline"
                >
                    {text}
                </a>
            ) : (
                text
            )}
            {you && <span className="text-muted-foreground"> (you)</span>}
        </span>
    );
};
