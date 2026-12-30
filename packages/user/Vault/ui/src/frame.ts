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
import { leftDockAs } from "./enter/dock";
import { epochs, raiseEpoch } from "./enter/epoch";
import { here } from "./place";
import { RUNNER_PAGE, RUNNER_PORT, type RunnerAsked } from "./sealed/wire";

const PASSKEY_OPS = "/passkey-ops.js";

/** Loaded by its address, not through the bundler: see passkey/ops-entry.ts. */
const passkeyOps = async (): Promise<PasskeyOps> => {
    const there = () => (globalThis as unknown as { vaultPasskeyOps?: PasskeyOps }).vaultPasskeyOps;
    if (!there()) await import(/* @vite-ignore */ PASSKEY_OPS);
    return there()!;
};

const core = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
// Where this frame is, as far as storage goes (place.ts): the worker cannot look.
core.postMessage({ place: here(), epochs: epochs() });

let runner: HTMLIFrameElement | undefined;

/**
 * Safety: sealed modules run in a walled frame that has no origin, storage or network of the vault's, and this page
 * hands it the worker's port without reading what crosses it.
 */
const sealedRunner = (asked: RunnerAsked) => {
    runner?.remove();
    runner = undefined;
    if (asked.runner !== "make") return;
    const made = document.createElement("iframe");
    made.setAttribute("sandbox", "allow-scripts");
    made.hidden = true;
    made.addEventListener("load", () => made.contentWindow?.postMessage({ type: RUNNER_PORT }, "*", [asked.port]), { once: true });
    made.src = RUNNER_PAGE;
    document.body.append(made);
    runner = made;
};

core.onmessage = (event: MessageEvent<{ id: string } | RunnerAsked>) => {
    if ("runner" in event.data) return sealedRunner(event.data);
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
    if (message.request?.op === "ks/entered" || message.request?.op === "ks/arrived" || message.request?.op === "ks/left") {
        const above = location.ancestorOrigins;
        const top = above && above.length ? above[above.length - 1] : undefined;
        const root = location.host.slice(location.host.indexOf(".") + 1);
        if (top !== undefined && top !== `${location.protocol}//${String(message.request.app)}.${root}`) {
            window.parent.postMessage({ type: "vault-reply", id: message.id, ok: false, code: "invalid-input", message: "not the app this frame is under" }, supervisor);
            return;
        }
    }
    // THE PERSON SIGNED OUT OF THE DOCK as an account (keystore.ts `ks/left` with `account`; the check above held it
    // to the app at the top): every copy of that account's keys kept anywhere in this browser stops standing
    // (enter/epoch.ts), before the worker is told, so that what it drops here is judged by the new number too.
    if (leftDockAs(message.request)) raiseEpoch(String(message.request.account));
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
