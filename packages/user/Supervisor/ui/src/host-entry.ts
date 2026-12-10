// THE HOST-ONLY FRAME (`/host.html`): the supervisor origin's frame for a
// page that uses `clientPlugin()` and nothing of the legacy supervisor.
//
// It is the frame's side of the host of client plugins (host/frame.ts) and
// nothing else: it relays the page to the user's shared worker, says who
// the page's app is entered as, reads their token when the host asks, and
// has a transaction signed. It does NOT run the legacy supervisor's
// startup: no plugin loader, no prefetch, no plugin lists, no query of its
// own but the chain id.
//
// WHAT IS LOADED WHEN
//   at once      this file, host/frame.ts and what they import (the device's
//                record of accounts, the messages), and `/common/chainid`.
//   when a page  who its app is entered as and the accounts connected to it,
//   opens, asks  by the session reader (host/session-reader.ts: the same
//   `session`,   records, read-only, with WebCrypto). No answer is told to
//   or the       the page as `unavailable`; the legacy path is NOT loaded
//   store        for it.
//   changes
//   if the host  the user's token, by the direct reader (host/token-reader.ts:
//   asks for it  the legacy store's own records, read-only, with WebCrypto).
//                Only the FIRST frame of a user is asked.
//   only when    the LEGACY supervisor (./supervisor and its plugin loader),
//   needed       imported on first use, for two things:
//                  - the token, when the direct reader has no answer (it
//                    fails closed; see its rules);
//                  - SIGNING: a transaction is still signed by the legacy
//                    key store behind `transact` (`Supervisor.hostSubmit`),
//                    so the FIRST transaction of a page pays for loading the
//                    legacy path; the next ones do not.
//
// Nothing here is given to a page: the rules of host/frame.ts hold (the app
// is read from the origin of the window that posted, never from a message).
import { CLIENT_HOST_ANSWERS, CLIENT_HOST_PROTOCOL, CLIENT_HOST_READY } from "@psibase/common-lib/messaging";

import { answerEntered, enteredMessage, handToVault } from "./entered-message";
import { chainId, makeCore } from "./core";
import { listenHeadless } from "./host/headless-listener";
import { ofThisNetwork } from "./host/origin";

const host = makeCore();

// THE USER'S LIST OF OUTSIDE HOSTS, FOR A DEVELOPER AND A TEST (gofractally/psibase#2456): until the
// supervisor's own screen for it exists, the list (host/outside-store.ts) is read and changed from HERE, the
// context of this frame: `outsideHosts.list(user)` and `outsideHosts.set(user, app, via, host, allowed)` in
// the browser's console with this frame chosen, or a test's script evaluated in it. A page of an app is of
// another origin and cannot reach this object; a plugin is a wasm module with no access to any object; no
// message this frame answers and no host call leads to it.
(globalThis as { outsideHosts?: unknown }).outsideHosts = {
    list: async (user: string) => (await import("./host/outside-store")).idbOutside(indexedDB).list(await chainId, user),
    set: async (user: string, app: string, via: string, host: string, allowed: boolean) =>
        (await import("./host/outside-store")).idbOutside(indexedDB).set(await chainId, user, app, via, host, allowed),
};

// As the legacy frame's `shouldHandleMessage` (main.ts): only the window
// that embeds this frame, only if it is the top window (or this origin's
// own page embeds it), only an origin of this network. Stricter than that
// one in two ways: the scheme and the port must be this frame's own.
const embedded = (() => {
    try {
        return window.top?.location.origin === window.location.origin;
    } catch {
        return false;
    }
})();
const accepted = (event: MessageEvent) => {
    if (event.source !== window.parent || !(window.parent === window.top || embedded)) return false;
    // This network's root or an app of it, in this frame's own scheme and port (origin.ts).
    return ofThisNetwork(event.origin);
};

// (The headless entry's one way of hearing its page: host/headless-listener.ts, which says why the core has none.)
listenHeadless(window, accepted, (event) => host.handle(event as MessageEvent<Parameters<typeof host.handle>[0]["data"]>));

// THE ONE MESSAGE TAKEN FROM ANOTHER WINDOW THAN THIS FRAME'S PAGE: the
// supervisor's switching page, open in a window of its own, says the app
// was just entered as another account (entered-message.ts, which says why
// that source may be taken and that it is this one type only). A statement
// that comes with it goes to the vault's frame beside this one, which
// alone decides whether to believe it; then this frame's pages have their
// session read again.
window.addEventListener("message", (event) => {
    const told = enteredMessage(event, host.serves);
    if (!told) return;
    void (async () => {
        const believed = told.statement ? await handToVault(told.app, told.statement).catch(() => false) : false;
        const followed = await host.reread(told.app).catch(() => false);
        answerEntered(event, told.id, { believed, followed });
    })();
});

// The page waits for this before it opens its channel. It says nothing but
// that this is the host-only frame and which messages it speaks.
// `answers`: what this frame answers besides protocol 1's requests (a page asks only for what is named).
if (window.parent !== window)
    window.parent.postMessage({ type: CLIENT_HOST_READY, protocol: CLIENT_HOST_PROTOCOL, answers: [...CLIENT_HOST_ANSWERS] }, "*");
