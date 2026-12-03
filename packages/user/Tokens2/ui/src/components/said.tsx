import { Fragment } from "react";

import { cn } from "@shared/lib/utils";

// AN ACCOUNT'S NAME is written `@name` by the plugin inside its sentences,
// and the record lists the names it wrote (`names`). The page marks
// `@<name>` for the names listed, in that text only, in the one style an
// account's name has everywhere: a link where it is an app, a span where
// it is a person. A memo is never given to this: it is shown as written.

const STYLE =
    "account-name whitespace-nowrap font-[650] text-[#1d4ed8] dark:text-[#8ab4ff]";

/** An account's name, in its one style. `href`: it is an app, and this is its site. */
export const AccountName = ({
    name,
    href,
    className,
}: {
    name: string;
    href?: string;
    className?: string;
}) =>
    href ? (
        <a
            href={href}
            data-account={name}
            className={cn(STYLE, "hover:underline", className)}
        >
            @{name}
        </a>
    ) : (
        <span data-account={name} className={cn(STYLE, className)}>
            @{name}
        </span>
    );

const escaped = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/**
 * One of the plugin's sentences, as given, with the names its record
 * lists marked. `sites`: the address of each name that is an app.
 */
export const Said = ({
    text,
    names,
    sites,
}: {
    text: string;
    names: readonly string[];
    sites?: Readonly<Record<string, string>>;
}) => {
    if (names.length === 0 || !text.includes("@")) return <>{text}</>;
    // The longest first, and whole: `@bob` is not marked inside `@bobby`.
    const listed = [...names].sort((a, b) => b.length - a.length).map(escaped);
    const parts = text.split(
        new RegExp(`@(${listed.join("|")})(?![a-z0-9-])`, "g"),
    );
    return (
        <>
            {parts.map((part, at) =>
                at % 2 ? (
                    <AccountName key={at} name={part} href={sites?.[part]} />
                ) : (
                    <Fragment key={at}>{part}</Fragment>
                ),
            )}
        </>
    );
};

/**
 * An amount as the plugin wrote it ("1,204.5000 PSI"), in its two parts:
 * the figure and the token's name, which the page sets in two elements.
 * `token` is the name the same record gives; an amount that does not end
 * in it is one part.
 */
export const figureOf = (amount: string, token: string): [string, string] =>
    token && amount.endsWith(` ${token}`)
        ? [amount.slice(0, -token.length - 1), token]
        : [amount, ""];
