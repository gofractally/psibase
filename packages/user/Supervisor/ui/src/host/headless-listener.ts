// THE HEADLESS ENTRY'S LISTENER: how the supervisor's frame under an app's
// own page (`/host.html`) hears that page.
//
// THE CORE HAS NO LISTENER OF ITS OWN (host/frame.ts gives a `handle` and
// attaches nothing to the window). Which messages reach the core is the
// ENTRY PAGE's to say, and each entry supplies exactly one way:
//   - this one, for the headless page: a request is taken from this frame's
//     PARENT window alone, and the app is read from the origin the browser
//     reports for it;
//   - the dock's (not built): requests are taken only from frames the dock
//     page made itself.
// An entry never has both: a page that drew the dock and also took requests
// from "whatever window is my parent or opener, by its origin" would let the
// window that opened it speak as an app. That is why this is a module of its
// own that only the headless entry imports (presenter.test.ts holds that).
import { isClientPluginRequest } from "@psibase/common-lib/messaging";

export const listenHeadless = (win: Pick<Window, "addEventListener">, accepted: (event: MessageEvent) => boolean, handle: (event: MessageEvent) => void) =>
    win.addEventListener("message", (event) => {
        if (!isClientPluginRequest(event.data)) return;
        if (!accepted(event)) {
            console.error("client host: a message from a window that is not this frame's page was refused");
            return;
        }
        handle(event);
    });
