// THE DOCK'S SMALL FRAME THAT OPENS A WINDOW OF ANOTHER NETWORK
// (gofractally/psibase#2444; main.ts, "another network").
//
// A window that a page opens can reach the page that opened it
// (`window.opener`) and, in some browsers, send it somewhere else. So the
// dock's own page does not open the window: this frame does, and the
// window's opener is THIS FRAME. Measured (two-chain-frames,
// measure-opener.mjs), for a window of another site opened this way:
//   Chromium 159   it can navigate neither the dock's tab (`opener.top`,
//                  `opener.parent`) nor this frame: SecurityError each time;
//   Firefox 159    it cannot navigate this frame, but it CAN navigate the
//                  dock's tab through `opener.top` and `opener.parent`.
// So this takes the risk away in one browser and not in the other, and
// costs nothing. Where the tab can still be sent away, the risk is the one
// accepted for this design: the page that replaced the dock is at another
// address (which the browser shows), a passkey is bound to its own host and
// signs nothing there, and what the other network's window answers is
// advice: what happened is read from the chain.
//
// The dock's page is the same origin as this frame and calls the one
// function below directly, inside the person's press. Nothing is heard from
// any other window: a message is taken only from the window this frame
// opened, at the origin it was opened for, both as the browser reports them.

export interface OpenedWindow {
    /** To that window, at its own origin and no other. */
    post(data: unknown): void;
    close(): void;
    readonly closed: boolean;
}

declare global {
    interface Window {
        /**
         * Whether the browser said, for THIS frame's own document, which page asked for it (`document.referrer`).
         * The dock's page asked for it just as it asks for an app's page, so `false` here means the browser tells
         * no site where a request comes from, and an app's host will refuse the dock (desk.ts `whyNotShown`).
         */
        saidWhoAsked?: boolean;
        /** Opens `href` (whose origin is `origin`) in a window of its own. `heard`: what that window sends. Undefined: the browser opened nothing. */
        openFor?: (href: string, origin: string, heard: (data: unknown) => void) => OpenedWindow | undefined;
    }
}

window.saidWhoAsked = document.referrer !== "";

window.openFor = (href, origin, heard) => {
    const opened = window.open(href, "_blank");
    if (!opened) return undefined;
    const listen = (event: MessageEvent) => {
        if (event.source === opened && event.origin === origin) heard(event.data);
    };
    window.addEventListener("message", listen);
    return {
        post: (data) => opened.postMessage(data, origin),
        close: () => {
            window.removeEventListener("message", listen);
            opened.close();
        },
        get closed() {
            return opened.closed;
        },
    };
};
