// WHAT ONE ANSWER OF A LIVE QUERY SAYS TO A PAGE. Apart from `/live.js` so that it is tested as it is, from
// answers the client plugin gave (../site-tests/read.test.mjs): this file imports nothing.

/** In the plugin's words, what a person can be told. */
export const said = (message) => (message === "not-signed-in" ? "Sign in first." : message ? String(message) : "It could not be read.");

/**
 * What one answer says to a page: `{ data, followed }`, or `{ error, followed: false }`. `read`: the query's own
 * reader of an answer's bytes (the run time's); `item`: what the plugin sent (`answer`: bytes; `followed`).
 * `data` is the query's data. A field that failed is the answer's `error`, in the plugin's words: a page then
 * shows nothing of the rest.
 */
export const itemOf = (read, item) => {
    let answer;
    try {
        answer = read(item.answer);
    } catch (e) {
        return { error: said(e?.message), followed: false };
    }
    if (answer.kind === "otherDefinitions") return { error: "Union Vote was updated. Reload this page.", followed: false };
    if (answer.kind !== "data") return { error: said(answer.reason), followed: false };
    if (answer.errors.length || !answer.data) return { error: said(answer.errors[0]?.message), followed: false };
    return { data: answer.data, followed: !!item.followed };
};
