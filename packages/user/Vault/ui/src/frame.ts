// The vault as Supervisor reaches it (gofractally/psibase#2334, sections 1
// and 3): a frame with no page of its own, which passes messages.
//
// - It takes messages from Supervisor's origin and nobody else: the origin
//   the browser puts on a message cannot be chosen by its sender, and the
//   frame also refuses to be anywhere but directly inside the window that
//   asks.
// - It takes Supervisor's word for which service is calling and for which
//   account. That is the one thing the vault trusts Supervisor for.
// - It holds no key itself. Each request goes to the vault's worker
//   (worker.ts), where the secret is used, and the worker's answer goes
//   back: a public key, a signature or derived bytes.
// - The exception is what Supervisor's sign-in page asks about a passkey:
//   a passkey can only be used from a page, so those requests are answered
//   here (passkey/ops.ts).

/** Supervisor's origin: this page's host with its first label replaced. */
const supervisor = `${location.protocol}//supervisor.${location.host.slice(location.host.indexOf(".") + 1)}`;

import type { PasskeyOps } from "./passkey/ops-entry";
import { epochs } from "./enter/epoch";
import { here } from "./place";
import { isAppName, putFor } from "./transit";

const PASSKEY_OPS = "/passkey-ops.js";

/** Loaded by its address, not through the bundler: see passkey/ops-entry.ts. */
const passkeyOps = async (): Promise<PasskeyOps> => {
    const there = () => (globalThis as unknown as { vaultPasskeyOps?: PasskeyOps }).vaultPasskeyOps;
    if (!there()) await import(/* @vite-ignore */ PASSKEY_OPS);
    return there()!;
};

const core = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
// Where this frame is, as far as storage goes (place.ts): the worker cannot look.
core.postMessage({ place: here() });

/** The app whose page is at the top of this frame, where the browser says and it is an app's of this network. */
const appAbove = (): string | undefined => {
    const above = location.ancestorOrigins;
    const top = above && above.length ? above[above.length - 1] : undefined;
    if (!top) return undefined;
    try {
        const url = new URL(top);
        const root = location.host.slice(location.host.indexOf(".") + 1);
        if (url.protocol !== location.protocol || !url.host.endsWith(`.${root}`)) return undefined;
        const app = url.host.slice(0, url.host.length - root.length - 1);
        return isAppName(app) ? app : undefined;
    } catch {
        return undefined;
    }
};

core.onmessage = (event: MessageEvent<{ id: string; detail?: { request?: unknown } }>) => {
    // A "no key here" answer carries this partition's one-time request (enter/request.ts). It is
    // left with the node for the app as well, as the entering frame leaves its own (transit.ts
    // `otk`): if the visitor goes on to make an account, the vault's own page finds it there,
    // whatever pages of other hosts they pass on the way (gofractally/psibase#2390).
    const request = event.data?.detail?.request;
    const app = typeof request === "string" ? appAbove() : undefined;
    if (app) void putFor("otk", app, request as string);
    window.parent.postMessage({ type: "vault-reply", ...event.data }, supervisor);
};

window.addEventListener("message", (event: MessageEvent) => {
    // Only Supervisor, and only as this frame's own parent.
    if (event.origin !== supervisor || event.source !== window.parent) return;
    const message = event.data;
    if (message?.type !== "vault-request" || typeof message.id !== "string") return;
    // What Supervisor's own sign-in page asks about a passkey (passkey/
    // wire.ts) is answered in this page, where a passkey can be used: only
    // for Supervisor itself, and only when its page is the one at the top
    // (not Supervisor inside an app, which passes on an app's calls).
    if (typeof message.request?.op === "string" && message.request.op.startsWith("pk/")) {
        const reply = (answer: object) => window.parent.postMessage({ type: "vault-reply", id: message.id, ...answer }, supervisor);
        if (message.service !== "supervisor" || window.parent !== window.top) {
            reply({ ok: false, code: "invalid-input", message: "not a request an app can make" });
            return;
        }
        // (Loaded by its address, not through the bundler: see passkey/ops-entry.ts.)
        void passkeyOps().then(({ PasskeyError, passkeyOp }) =>
            passkeyOp(message.request).then(
                (value) => reply({ ok: true, value }),
                (e) =>
                    reply({
                        ok: false,
                        code: e instanceof PasskeyError ? e.code : "failed",
                        message: e instanceof Error ? e.message : String(e),
                    }),
            ),
        );
        return;
    }
    // A statement of who an app is entered as (keystore.ts `ks/entered`) is
    // for the app whose page is at the top, and the browser says which that
    // is where it lists this frame's ancestors: Supervisor's word for the
    // app is then not needed, and one that differs is refused. (Where the
    // browser gives no such list, it is Supervisor's word, as for every
    // other request here.)
    if (message.request?.op === "ks/entered" || message.request?.op === "ks/arrived") {
        const above = location.ancestorOrigins;
        const top = above && above.length ? above[above.length - 1] : undefined;
        const root = location.host.slice(location.host.indexOf(".") + 1);
        if (top !== undefined && top !== `${location.protocol}//${String(message.request.app)}.${root}`) {
            window.parent.postMessage({ type: "vault-reply", id: message.id, ok: false, code: "invalid-input", message: "not the app this frame is under" }, supervisor);
            return;
        }
    }
    core.postMessage({
        id: message.id,
        service: message.service,
        account: message.account,
        request: message.request,
        epochs: epochs(),
    });
});

// Not framed by Supervisor: nothing to do here.
if (window.parent !== window) window.parent.postMessage({ type: "vault-ready" }, supervisor);
