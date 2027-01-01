// Supervisor's side of the vault (gofractally/psibase#2334, section 1).
//
// The vault is another origin, vault.<root>. It holds its secret and every
// private key; this origin holds none and never receives one. What crosses
// is a request (which service is calling, for which account, which
// operation) and an answer that is a public key, a signature or derived
// bytes.
//
// The vault's frame is made the first time something asks for a key and
// kept for the life of this page. A page that only reads never loads it
// (section 8).
import { siblingUrl } from "@psibase/common-lib";

import { forPost, notPosted } from "../../../Vault/ui/src/keystore-wire";

export interface VaultAnswer {
    ok: boolean;
    /**
     * As the vault's frame answered. A byte member of a `ks/` answer is a Uint8Array OF THE WINDOW THAT HEARD THE
     * REPLY, which is the page's above where that page's frame is shared (`sharedByParent`): whoever reads one
     * reads it by what it is (Vault ui keystore-wire.ts `bytesExactly`), never by `instanceof`.
     */
    value?: unknown;
    /** "locked", "unavailable", or the vault's own code for a refusal. */
    code?: string;
    message?: string;
    /** What goes with a refusal that can be acted on (whose vault is locked). Never anything secret. */
    detail?: Record<string, unknown>;
}

const LOAD_MS = 15_000;
const ANSWER_MS = 30_000;

const origin = () => siblingUrl(null, "vault", null);

/**
 * Starts loading the vault's frame now, for a page that knows it is about
 * to need it (the sign-in page, once a log-in is under way). Never called
 * for a page that may not need a key.
 */
export const warmVault = (): void => {
    if (!sharedByParent()) void open().catch(() => undefined);
};

/** This window may ask the vault through the page above it, as the page itself does (see `vaultRequest`). */
export const shareVaultFrame = (): void => {
    (window as unknown as SharesVault).psibaseVaultRequest = vaultRequest;
};

interface SharesVault {
    psibaseVaultRequest?: typeof vaultRequest;
}

/**
 * The supervisor inside one of Supervisor's own pages (the sign-in page)
 * uses that page's frame of the vault instead of loading a second one: the
 * page is this origin's, offers it (`shareVaultFrame`), and the vault's
 * frame answers this origin whichever of its windows asks.
 */
const sharedByParent = (): typeof vaultRequest | undefined => {
    try {
        if (window.parent === window || window.parent.location.origin !== window.location.origin) return undefined;
        return (window.parent as unknown as SharesVault).psibaseVaultRequest;
    } catch {
        // The page above is another origin's (an app's): its frame is not ours to use.
        return undefined;
    }
};

/** Whether the vault's frame is loaded already. */
export const vaultIsOpen = () => frame !== undefined;

/** The vault's page for an account: where its vault is made or unlocked. */
export const vaultPage = (account: string) =>
    `${origin()}/?${new URLSearchParams({ account })}`;

let frame: Promise<Window> | undefined;

const open = (): Promise<Window> =>
    (frame ??= new Promise<Window>((resolve, reject) => {
        const el = document.createElement("iframe");
        el.hidden = true;
        el.title = "";
        el.setAttribute("aria-hidden", "true");
        // The account's passkey is the vault's. Where this page is one of
        // Supervisor's own (sign-in), the vault's frame may use it; inside
        // an app Supervisor has no such permission to pass on, and the
        // vault takes no passkey request there (Vault frame.ts).
        el.allow = "publickey-credentials-get";
        const fail = (why: string) => {
            window.removeEventListener("message", ready);
            el.remove();
            frame = undefined;
            reject(new Error(why));
        };
        const timer = window.setTimeout(() => fail("the vault did not answer"), LOAD_MS);
        const ready = (event: MessageEvent) => {
            if (
                event.origin !== origin() ||
                event.source !== el.contentWindow ||
                event.data?.type !== "vault-ready"
            )
                return;
            window.clearTimeout(timer);
            window.removeEventListener("message", ready);
            resolve(el.contentWindow!);
        };
        window.addEventListener("message", ready);
        el.addEventListener("error", () => fail("the vault could not be loaded"));
        el.src = `${origin()}/frame.html`;
        document.body.append(el);
    }));

/**
 * One operation for `service` acting as `account`. Both are Supervisor's
 * own knowledge of who is calling; the vault takes its word for them, and
 * for nothing else. Never rejects: a vault that cannot be reached is an
 * answer too.
 */
export const vaultRequest = async (
    service: string,
    account: string,
    request: unknown,
    /** How long to wait: longer for what a person has to answer. */
    answerMs = ANSWER_MS,
): Promise<VaultAnswer> => {
    const above = sharedByParent();
    if (above) return above(service, account, request, answerMs);
    let target: Window;
    try {
        target = await open();
    } catch (e) {
        return { ok: false, code: "unavailable", message: (e as Error).message };
    }
    const id = window.crypto.randomUUID();
    return new Promise<VaultAnswer>((resolve) => {
        const done = (answer: VaultAnswer) => {
            window.clearTimeout(timer);
            window.removeEventListener("message", heard);
            resolve(answer);
        };
        const timer = window.setTimeout(
            () => done({ ok: false, code: "unavailable", message: "the vault did not answer" }),
            answerMs,
        );
        const heard = (event: MessageEvent) => {
            if (
                event.origin !== origin() ||
                event.source !== target ||
                event.data?.type !== "vault-reply" ||
                event.data.id !== id
            )
                return;
            const { ok, value, code, message, detail } = event.data;
            done({ ok: ok === true, value, code, message, detail });
        };
        // THE ONE PLACE THIS ORIGIN POSTS TO THE VAULT'S FRAME. The message is walked whole first (`forPost`): every
        // typed array in it, at any depth, leaves as a new array of exactly its own size, because a browser copies
        // the WHOLE buffer a typed array is a window onto. A request that holds what cannot be made so (a bare
        // ArrayBuffer, a DataView) is not posted: its caller is answered that, in words. No transfer list is passed.
        // THE POST ITSELF IS INSIDE WHAT ANSWERS THAT: a value the walk lets through and the browser refuses to copy
        // (a function, a symbol) is answered the same way, and this function never rejects.
        try {
            const message = forPost({ type: "vault-request", id, service, account, request });
            window.addEventListener("message", heard);
            target.postMessage(message, origin());
        } catch (e) {
            done({ ok: false, code: "invalid-input", message: notPosted(e) });
        }
    });
};
