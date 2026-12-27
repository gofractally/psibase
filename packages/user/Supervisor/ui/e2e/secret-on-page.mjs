// A WINDOW WITH A SECRET ON ITS PAGE: NO PICTURE OF IT IS TAKEN AND ITS TEXT IS NOT READ.
//
// A walk can have a signing key on a page: shown by the vault's page where the person exports it, typed into the
// sign-in page's form where they bring it to another browser. A walk's pictures and the text a failed step prints of
// its window (signin-lib.mjs `snap`, `step`) are files on disk and lines of a kept log. So that neither can hold the
// key, whatever fails and wherever:
//
//   - the walk MARKS the window before the key can be on its page (`on`), and takes the mark off (`off`) only once it
//     has READ that the page holds the key no more;
//   - of a marked window `picture` does not call what takes the picture, and `text` does not call what reads the text:
//     each gives fixed words that say why, and those stand where the file's name or the text would;
//   - a step that fails in between never reaches `off`, so what the failure records of that window is its address,
//     its frames' addresses and the end of its log, and nothing of what the page shows.
//
// No browser is needed to hold this: ./secret-on-page.selftest.mjs hands it stand-ins that record whether they were
// called.

/** What stands where a picture's file would be named. */
export const NO_PICTURE = "no picture: a key may be on this window's page";
/** What stands where the page's text would be. */
export const NO_TEXT = "not read: a key may be on this window's page";

/** The windows of one walk that have a secret on their page, and what is recorded of a window. */
export const secretPages = () => {
    const marked = new Set();
    return {
        /** A secret can be on `window`'s page from here. */
        on: (window) => void marked.add(window),
        /** It is there no more: the caller has read that it is not. */
        off: (window) => void marked.delete(window),
        /** What `take` gives (a picture's file), or NO_PICTURE where a secret is on `window`'s page: `take` is then NOT CALLED. */
        picture: async (window, take) => (marked.has(window) ? NO_PICTURE : await take()),
        /** What `read` gives (the page's text), or NO_TEXT where a secret is on `window`'s page: `read` is then NOT CALLED. */
        text: async (window, read) => (marked.has(window) ? NO_TEXT : await read()),
    };
};
