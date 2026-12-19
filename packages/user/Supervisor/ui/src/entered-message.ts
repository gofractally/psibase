// THE ONE MESSAGE a supervisor frame under an app's page takes from a window
// that is not the page that embeds it (gofractally/psibase#2390): the
// supervisor's SWITCHING PAGE, open in a window of its own beside the app's
// page, says that the app has just been entered as another account, so
// that the frame reads who the app is entered as again and its page
// follows without loading again.
//
//   switching page -> frame   { type: "psibase/entered", v: 1, id, app, statement? }
//   frame -> switching page   { type: "psibase/entered-done", v: 1, id, believed, followed }
//
// WHY THIS SOURCE MAY BE TAKEN, AND WHAT IT CAN DO. Every other message of
// a supervisor frame comes from the page that embeds it, and the app is
// read from that page's origin. This one comes from a top-level page of the
// supervisor's OWN origin (`fromSwitchingPage`: the message's origin is
// this document's, exactly, and its source is a top-level window showing
// `/switch.html`). A page of this origin already holds everything this
// frame is trusted with, so nothing is lent to it. And the message decides
// nothing by itself:
//   - it carries no account. Who the app is entered as is READ again, from
//     this origin's own records (where storage is shared the switching
//     page wrote them) or from the vault's frame beside this one (where
//     this frame is kept apart: Safari);
//   - `statement` is handed to the vault's frame unread (`ks/entered`),
//     which believes it only as it believes one from an app's entering
//     page: signed by the account's own key, for this app, answering this
//     partition's one pending request, the last answer made, once;
//   - `app` only says which app's pages are meant, and is acted on only by
//     a frame that is under a page of that app.
// So the worst a forged one could do (it would take a script running on
// this origin) is make a frame read again what it would read anyway.
// No other type is taken from such a window, here or anywhere.
import { appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { serviceFromOrigin } from "./host/origin";

export const ENTERED = "psibase/entered";
export const ENTERED_DONE = "psibase/entered-done";

export interface Entered {
    id: string;
    app: string;
    statement?: string;
}

const APP = appNamePattern;

/** Whether `event` came from this origin's own switching page, open as a top-level page. */
const fromSwitchingPage = (event: MessageEvent): boolean => {
    if (event.origin !== window.location.origin) return false;
    const from = event.source as Window | null;
    if (!from || from === window || from === window.parent) return false;
    try {
        // (Readable because it is this origin's; anything else throws, and is not it.)
        return from.top === from && from.location.origin === window.location.origin && from.location.pathname === "/switch.html";
    } catch {
        return false;
    }
};

/** The app whose page is at the top of this frame, where the browser says. */
const appAbove = (): string | undefined => {
    const above = window.location.ancestorOrigins;
    return above && above.length ? serviceFromOrigin(above[above.length - 1]) : undefined;
};

/**
 * What `event` says, if it is this message, from the switching page, for a
 * frame under a page of the app it names; nothing otherwise. `serves`: the
 * apps of the pages this frame has answered, for a browser that does not
 * list a frame's ancestors.
 */
export const enteredMessage = (event: MessageEvent, serves: () => string[]): Entered | undefined => {
    const said = event.data as { type?: unknown; v?: unknown; id?: unknown; app?: unknown; statement?: unknown } | null;
    if (!said || said.type !== ENTERED || said.v !== 1) return undefined;
    if (window.parent === window || !fromSwitchingPage(event)) return undefined;
    if (typeof said.id !== "string" || said.id.length > 64 || typeof said.app !== "string" || !APP.test(said.app)) return undefined;
    const above = window.location.ancestorOrigins ? appAbove() : undefined;
    if (window.location.ancestorOrigins ? above !== said.app : !serves().includes(said.app)) return undefined;
    const statement = typeof said.statement === "string" && said.statement.length <= 400 ? said.statement : undefined;
    return { id: said.id, app: said.app, statement };
};

/** The frame's answer, to the switching page's window and this origin only. */
export const answerEntered = (event: MessageEvent, id: string, done: { believed: boolean; followed: boolean }) => {
    try {
        (event.source as Window).postMessage({ type: ENTERED_DONE, v: 1, id, ...done }, window.location.origin);
    } catch {
        // The window is gone: nobody to tell.
    }
};

/** Hands a statement to the vault's frame beside this one; whether it was believed. */
export const handToVault = async (app: string, statement: string): Promise<boolean> => {
    const { vaultRequest } = await import("./vault-client");
    const answer = await vaultRequest("host", "host", { op: "ks/entered", app, statement });
    return answer.ok && (answer.value as { believed?: unknown } | undefined)?.believed === true;
};
