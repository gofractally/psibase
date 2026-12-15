/**
 * How a failed creation is drawn on the invite's page: the page's own sentence, and under it THE CHAIN'S OWN WORDS
 * BEHIND "Details" (closed until pressed), when there are any. The words are written as text, never as markup,
 * and never into the sentence.
 */

/** As much of an element as the drawing writes. */
export type Drawn = { textContent: string | null; id: string };

/**
 * `make` makes an element (a `details` is made closed by every browser, and nothing here opens it); `put` appends
 * elements to one.
 */
export const drawFailure = <E extends Drawn>(alert: E, text: string, detail: string | undefined, make: (tag: "details" | "summary" | "p") => E, put: (into: E, ...parts: E[]) => void): void => {
    alert.textContent = text;
    if (!detail) return;
    const why = make("details");
    why.id = "why";
    const summary = make("summary");
    summary.textContent = "Details";
    const words = make("p");
    words.id = "why-text";
    words.textContent = detail;
    put(why, summary, words);
    put(alert, why);
};
