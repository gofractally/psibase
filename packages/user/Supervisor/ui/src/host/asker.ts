// WHOSE TRANSACTION IT IS, where the key is reached (frame.ts `sign`).
//
// A frame of this code has a page for every channel it opened. Under an
// app's own page that is one page. In the dock it is one for each app's
// frame, all in the same document, and all of one user, so ONE host serves
// them and was started when the first of them opened. Nothing about a
// transaction may be taken from "the page this host was started for": the
// app whose rules and whose entry it is checked against is the app of the
// page whose channel asked, by the origin the browser gave when that
// channel was opened.
export const askerOf = <P extends { channel: unknown; origin: string }>(pages: Iterable<P>, channel: unknown): P | undefined => {
    for (const page of pages) if (page.channel === channel) return page;
    return undefined;
};
