// What the views of the sign-in page share.
import { accountNamePattern, freeAccountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { type GuestSession } from "../guest-session";
import { type Network } from "./device";
import { type Carried, type Unlocked } from "./passkey";
import { noteResponse, noteSending } from "../host/signed-log";
import { requireInBlock } from "./push-reply";

export type View =
    | "welcome"
    | "account"
    | "manage"
    | "working"
    | "done"
    | "refused"
    | "unsupported"
    | "leave"
    /** The node's admin page asked for a passkey's keys for an account (handover-request.ts). */
    | "handover";

export interface PageContext {
    session: GuestSession;
    /** The app the visitor is on their way to, and the page in it. */
    app: string;
    path: string;
    rootName: string;
    net: Network;
    $: <T extends HTMLElement>(id: string) => T;
    show: (view: View) => void;
    working: (title: string, detail?: string) => void;
    /**
     * Asks for a passkey. Each account has its own: `account` names the
     * one the action is about, and its passkey is asked for if this browser
     * knows which that is. Without `account`, or for one whose passkey is
     * not known here (it is being brought to this browser), the passkey
     * this browser last signed in with is asked for. The caller checks that
     * what comes back opens the account, and wipes it when it is finished.
     */
    unlock: (
        why: string,
        detail?: string,
        account?: string,
        /**
         * What the passkey is for, so that the step can finish it when the
         * visitor is back from the vault's page (`carried`).
         */
        carry?: Carried,
    ) => Promise<Unlocked>;
    /**
     * What the visitor chose on this step before they were sent to the
     * vault's page for their passkey, once: they are back, the passkey was
     * used, and the step carries the action on without asking for it again.
     */
    carried: () => Carried | undefined;
    /**
     * Leaves for the app: as `account`, or as a guest. `signedIn` says the
     * account was just signed in to the app and need not be again.
     */
    enterApp: (account?: string, signedIn?: boolean) => Promise<void>;
    /**
     * The ways to make a new account through a sign-in provider, as the
     * first screen offers them ("Continue with GitHub"): for the chooser,
     * beside the accounts this browser already knows. `start` leaves for
     * the provider.
     */
    signupOptions: () => Promise<{ label: string; start: () => Promise<void> }[]>;
    isCancelled: (e: unknown) => boolean;
    /**
     * Logs in to `account` with its passkey, as the first screen's "Log in" does for a name typed there: for an
     * account this browser lists and was signed out of. Nothing is typed. `other`: with its secret key in place
     * of the passkey, as that screen's "Other options" does (asked for on the vault's page).
     */
    logIn: (account: string, other?: boolean) => Promise<void>;
    /** Opens another step of this page, keeping the destination. */
    go: (step: "account" | "manage", extra?: Record<string, string>) => void;
    /**
     * The accounts' list is drawn (manage.ts), and this is how the page has it drawn again with `say` above it: for
     * "Sign out of this browser", which is the page's own press under every step, where it stopped with accounts
     * still on this browser (remove-here.ts).
     */
    listed: (redraw: (say: string) => Promise<void>) => void;
    /**
     * Whether the round is a QUIET one, as the page reads it (main.ts `isQuiet`; quiet.ts): for the one door a choice
     * the person made goes through (passkey.ts `personChose`), which drops nothing in a round no person began.
     */
    quiet: () => boolean;
}

/** A small element builder for the views that are made in code. */
export const el = <K extends keyof HTMLElementTagNameMap>(
    tag: K,
    props: { class?: string; text?: string; type?: string } = {},
    ...children: (Node | string)[]
): HTMLElementTagNameMap[K] => {
    const node = document.createElement(tag);
    if (props.class) node.className = props.class;
    if (props.text !== undefined) node.textContent = props.text;
    if (props.type) node.setAttribute("type", props.type);
    node.append(...children);
    return node;
};

export const linkButton = (label: string, run: () => void) => {
    const b = el("button", { class: "si-link", text: label, type: "button" });
    b.addEventListener("click", run);
    return b;
};

/** Fills a line of links, separated by dots. */
export const setLinks = (
    line: HTMLElement,
    links: { label: string; run: () => void }[],
) => {
    line.textContent = "";
    line.hidden = links.length === 0;
    links.forEach((link, i) => {
        if (i) line.append(" · ");
        line.append(linkButton(link.label, link.run));
    });
};

/** Sends a transaction the node prepared, and waits until it is in a published block. */
export const pushPreparedToBlock = async (transactOrigin: string, hex: string) => {
    const bytes = Uint8Array.from(hex.match(/.{2}/g) ?? [], (b) => parseInt(b, 16));
    await requireInBlock(await pushPreparedBytes(transactOrigin, bytes));
};

// Already proved by the caller. This transport never signs, sets a user
// or attaches any account bearer. Keep both sides of the signed log.
export const pushPreparedBytes = async (transactOrigin: string, bytes: Uint8Array<ArrayBuffer>, app?: string, person?: string) => {
    const sent = noteSending(bytes, { path: "prepared", ...(app ? { app, shell: "home", person } : {}) }, transactOrigin);
    let res: Response | undefined;
    try {
        res = await fetch(`${transactOrigin}/push_transaction?wait_for=block`, {
            method: "POST", credentials: "omit", redirect: "error",
            headers: { "Content-Type": "application/octet-stream", Accept: "application/json" },
            // Keep the deadline through the response body too. A stalled node must
            // release the dock's single pending send even if the page has gone away.
            signal: AbortSignal.timeout(100_000),
            body: new Blob([bytes]),
        });
        return res;
    } finally {
        noteResponse(sent, res);
    }
};

/**
 * Something for the first screen to say once, when a step of this page
 * sends the visitor back to it. It is kept for the tab and not put in the
 * address: a link must not be able to make this page say things.
 */
export const SAY_ONCE_KEY = "psibase.sign-in.say-once.v1";

export const NAME_RULE = freeAccountNamePattern;
export const ANY_NAME_RULE = accountNamePattern;
