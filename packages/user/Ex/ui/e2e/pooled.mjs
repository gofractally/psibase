// WHAT IS POOLED OF BOTH TOKENS, as the page writes it ("12.9881 AURUM + 53.57496494 ARGENT"), read the same way by
// the walk on a node (ex-walk.mjs) and by the walk of the mock build (ex-mock.mjs): the two tokens are called what
// the page calls them in that market, and that is read from the page's strip, never written into a walk. (The mock
// walk is where this reading is shown able to fail: a page that names a token wrongly in such a line is red there.)

/**
 * What the page calls a market's two tokens, from the two tokens of the strip (`#pair .tok`): the strip writes each
 * token's name over its handle, whole. The name is the one the market's maker gave the token there; a token without
 * one stands by its handle alone, and is called by it. Given to a locator's `evaluateAll`: it runs in the page.
 */
export const namesOf = (tokens) => tokens.map((t) => (t.querySelector(".nm") ?? t.querySelector(".hd"))?.textContent ?? "");

/**
 * The two amounts of a line "<amount> <first name> + <amount> <second name>", as written; null where the line is not
 * that, with those two names in that order. (The line's spaces are left out of the comparison: where a line breaks
 * between a figure and its token, one engine's text of it has no space there.)
 */
export const pooled = (line, names) => {
    const tight = (text) => String(text ?? "").replace(/\s/g, ""), exact = (text) => tight(text).replace(/[.*+?^${}()|[\]\\]/g, "\\$&"); // prettier-ignore
    if (names.length !== 2 || !names.every((n) => tight(n))) return null;
    const found = new RegExp(`^([\\d,.]+)${exact(names[0])}\\+([\\d,.]+)${exact(names[1])}$`).exec(tight(line));
    return found ? [found[1], found[2]] : null;
};
