// What the views of the sign-in page share.
import { type GuestSession } from "../guest-session";
import { type Network } from "./device";
import { type Unlocked } from "./passkey";

export type View =
    | "welcome"
    | "fallback"
    | "account"
    | "manage"
    | "working"
    | "done"
    | "refused"
    | "unsupported";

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
     *
     * `creating`: this is the creation of the account the visitor asked for
     * on the first screen, which may use what their passkey unlocked there
     * instead of asking again.
     */
    unlock: (why: string, detail?: string, account?: string, creating?: boolean) => Promise<Unlocked>;
    /**
     * Leaves for the app: as `account`, or as a guest. `signedIn` says the
     * account was just signed in to the app and need not be again.
     */
    enterApp: (account?: string, signedIn?: boolean) => Promise<void>;
    isCancelled: (e: unknown) => boolean;
    /** Opens another step of this page, keeping the destination. */
    go: (step: "account" | "manage", extra?: Record<string, string>) => void;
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

/** Sends a transaction the node prepared, and waits until it is applied. */
export const pushPrepared = async (transactOrigin: string, hex: string) => {
    const bytes = Uint8Array.from(hex.match(/.{2}/g) ?? [], (b) => parseInt(b, 16));
    const res = await fetch(`${transactOrigin}/push_transaction?wait_for=applied`, {
        method: "POST",
        headers: {
            "Content-Type": "application/octet-stream",
            Accept: "application/json",
        },
        body: new Blob([bytes.buffer as ArrayBuffer]),
    });
    const trace = res.ok
        ? ((await res.json()) as { error?: string | null })
        : { error: await res.text() };
    if (trace.error) throw new Error(trace.error);
};

/**
 * Why the account step sent the visitor back to the first screen, to be
 * said there once. It is kept for the tab and not put in the address: a
 * link must not be able to make this page say what became of a passkey.
 */
export const STARTED_OVER_KEY = "psibase.sign-in.started-over.v1";
export interface StartedOver {
    /** The name that could not be had. */
    name: string;
    /** Why, in the network's words. */
    problem?: string;
    /** What became of the passkey that was made for it. */
    passkey: "removed" | "left" | "kept";
}

export const NAME_RULE = /^[a-z][a-z0-9-]{7,9}$/;
export const ANY_NAME_RULE = /^[a-z][a-z0-9-]{0,9}$/;
