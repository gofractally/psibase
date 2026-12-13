// The dock, as a dummy data layer meets it (packages/user/UI-LOOP.md). In the stand-in (packages/ui-loop/frame.html)
// the sheet is drawn where Home draws it, from under the bar, and the person looking answers it. Nothing here is in
// a live build.

let next = 0;

/** One question put to the stand-in, and its yes or no. */
const put = (message: object): Promise<boolean> => {
    const id = ++next;
    return new Promise((done) => {
        const heard = (event: MessageEvent) => {
            if (event.source !== window.parent || event.data?.type !== "ui-loop:answer" || event.data.id !== id) return;
            window.removeEventListener("message", heard);
            done(event.data.allowed === true);
        };
        window.addEventListener("message", heard);
        window.parent.postMessage({ ...message, id }, "*");
    });
};

/**
 * A press of "Install" in a page: the dock is asked, and `how` is what the press comes to in this scenario.
 * "prompt": the browser gave the dock its own question to install, and the dock shows it now; "howto": it gave
 * none, and the dock opens Home’s how-to; "installed": this browser has the app already, and the dock says so.
 * Answers whether the person installed it. Opened alone (no stand-in around the page): no.
 */
export const askDockToInstall = (how: "prompt" | "howto" | "installed"): Promise<boolean> =>
    window.parent === window ? Promise.resolve(false) : put({ type: "ui-loop:install", how });

/**
 * Home asks the person whether this app may contact `domain`, a host outside the network. The app cannot draw the
 * question or answer it. Opened alone (no stand-in around the page) the answer is yes.
 */
export const askHomeToAllow = (domain: string): Promise<boolean> => {
    if (window.parent === window) return Promise.resolve(true);
    return put({ type: "ui-loop:ask", domain });
};
