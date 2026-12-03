// What the sign-in page carries for the vault on the way into an app
// (gofractally/psibase#2334, "keys in each app's partition"; the node's
// part is gofractally/psibase#2380).
//
// A visitor who is not signed in to an app is sent by the node to an
// entering page on the app's own host, which holds the vault's frame. That
// frame gives the page a REQUEST, and the page sends the visitor here with
// it (`enter`), and a second time at most with `enterAgain=1`. The request
// is the vault's: this page passes it on to the vault's own page byte for
// byte, in the address, and never reads, logs or keeps it.
const query = new URLSearchParams(window.location.search);

/** The two parameters as they came, for every address of this page that carries the destination on. */
export const enterParams = (): Record<string, string> => {
    const enter = query.get("enter");
    if (!enter) return {};
    return { enter, ...(query.get("enterAgain") === "1" ? { enterAgain: "1" } : {}) };
};

/** Whether this page was opened from an app's entering page. */
export const fromEnteringPage = (): boolean => query.has("enter");
/** And for the second time. */
export const enteringAgain = (): boolean => query.get("enterAgain") === "1";
