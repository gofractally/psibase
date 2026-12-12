/**
 * AN ACCOUNT'S NAME, the one way this page shows one: with the `@` mark
 * in front, in one style (trade.css `.trade-account`), whole and never
 * broken across lines. For names the program put there (the signed-in
 * account), never for text somebody wrote. `href`: the name is an app's
 * and this is its site.
 *
 * (The tree has no shared component for this yet; Mining, Escrow and the
 * app store each carry the same few lines. When shared-ui has one, this
 * file is its one caller here. It names no library, so the page over its
 * mock draws names the same way.)
 */
export const AccountName = ({ name, href, you = false }: { name: string; href?: string; you?: boolean }) => {
    const text = (
        <span data-account={name} className="trade-account">
            @{name}
        </span>
    );
    return (
        <span className="trade-account-wrap">
            {href ? <a href={href}>{text}</a> : text}
            {you && <span className="trade-account-you"> (you)</span>}
        </span>
    );
};
