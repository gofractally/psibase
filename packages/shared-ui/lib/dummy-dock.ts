// The dock, as a dummy data layer meets it (packages/user/UI-LOOP.md). In the stand-in (packages/ui-loop/frame.html)
// the sheet is drawn where Home draws it, from under the bar, and the person looking answers it. Nothing here is in
// a live build.

let next = 0;

/**
 * Home asks the person whether this app may contact `domain`, a host outside the network. The app cannot draw the
 * question or answer it. Opened alone (no stand-in around the page) the answer is yes.
 */
export const askHomeToAllow = (domain: string): Promise<boolean> => {
    if (window.parent === window) return Promise.resolve(true);
    const id = ++next;
    return new Promise((done) => {
        const heard = (event: MessageEvent) => {
            if (event.source !== window.parent || event.data?.type !== "ui-loop:answer" || event.data.id !== id) return;
            window.removeEventListener("message", heard);
            done(event.data.allowed === true);
        };
        window.addEventListener("message", heard);
        window.parent.postMessage({ type: "ui-loop:ask", id, domain }, "*");
    });
};
