/**
 * How a failed creation is drawn on the invite's page: the page's own sentence, and under it THE CHAIN'S OWN WORDS
 * BEHIND "Details" (closed until pressed), when there are any. The words are written as text, never as markup,
 * and never into the sentence.
 */

/** As much of an element as the drawing uses. */
export type Drawn = { textContent: string | null; id: string; append(...nodes: Drawn[]): void };

/** Makes an element; a `details` is made closed by every browser, and nothing here opens it. */
export type Make = (tag: "details" | "summary" | "p") => Drawn;

export const drawFailure = (alert: Drawn, text: string, detail: string | undefined, make: Make): void => {
    alert.textContent = text;
    if (!detail) return;
    const why = make("details");
    why.id = "why";
    const summary = make("summary");
    summary.textContent = "Details";
    const words = make("p");
    words.id = "why-text";
    words.textContent = detail;
    why.append(summary, words);
    alert.append(why);
};
