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
// - And the dock's sign-out as an account where the worker failed: the
//   page then takes away itself what that sign-out takes away here, by the
//   same script (`leftDockHere`). It opens no record to do so.
// - And what that sign-out asks of the node: this page asks it, as the
//   request comes, on every road it then takes (the listener below).

/** Supervisor's origin: this page's host with its first label replaced. */
const supervisor = `${location.protocol}//supervisor.${location.host.slice(location.host.indexOf(".") + 1)}`;

import type { PasskeyOps } from "./passkey/ops-entry";
import { DOCK_APP, leftDockAs } from "./enter/dock";
import { epochs, raiseEpoch } from "./enter/epoch";
import { forPost, notPosted } from "./keystore-wire";
import { here } from "./place";
import { RUNNER_PAGE, RUNNER_PORT, type RunnerAsked } from "./sealed/wire";
import { endInTransit } from "./transit";

const PASSKEY_OPS = "/passkey-ops.js";

/** The origin of the page at the top, where the browser lists what is above this frame (nearest first); nothing where it gives no such list. */
const pageAtTop = (): string | undefined => {
    const above = location.ancestorOrigins;
    return above && above.length ? above[above.length - 1] : undefined;
};
/** The origin of the pages of `app`, at this host's root. */
const originOf = (app: string): string => `${location.protocol}//${app}.${location.host.slice(location.host.indexOf(".") + 1)}`;
/**
 * WHETHER THE DOCK'S SIGN-OUT AS AN ACCOUNT CAN COME TO THIS FRAME: the page at the top is the dock's, or the browser
 * does not say which page is at the top (Supervisor's word for the app is then taken: the listener below). Under any
 * other page a `ks/left` that names the dock is refused before it is looked at as a sign-out.
 */
const underDock = (): boolean => {
    const top = pageAtTop();
    return top === undefined || top === originOf(DOCK_APP);
};

/**
 * THE ONE PLACE THIS FRAME POSTS TO SUPERVISOR'S WINDOW. Whatever is posted is walked whole first (keystore-wire.ts
 * `forPost`): every typed array in it, at any depth, leaves as a new array of exactly its own size, because a
 * browser copies the WHOLE buffer a typed array is a window onto, and the rest of such a buffer may hold a secret.
 * A message that holds what cannot be made so (a bare ArrayBuffer, a DataView) is NOT POSTED: the one who asked is
 * told that, in words and nothing else, in its place. No transfer list is ever passed.
 *
 * THE POST ITSELF IS INSIDE WHAT ANSWERS THAT: a value the walk lets through and the browser refuses to copy (a
 * function, a symbol) ends the same way, so that no request is left with no answer for Supervisor to wait out.
 */
const post = (message: { type: string; id?: unknown } & Record<string, unknown>): void => {
    try {
        window.parent.postMessage(forPost(message), supervisor);
    } catch (e) {
        if (typeof message.id !== "string") return;
        window.parent.postMessage({ type: "vault-reply", id: message.id, ok: false, code: "failed", message: notPosted(e) }, supervisor);
    }
};

/** A request that is answered `failed` by this page itself, in words of its own that repeat nothing of the request. */
const failed = (id: string, message: string) => post({ type: "vault-reply", id, ok: false, code: "failed", message });

/** The passkey operations where their script is in this page already (it leaves them here: passkey/ops-entry.ts); nothing where it is not. */
const opsInPage = (): PasskeyOps | undefined => (globalThis as unknown as { vaultPasskeyOps?: PasskeyOps }).vaultPasskeyOps;

/** The load of the passkey operations that is open now; none where none is. */
let opsLoad: Promise<PasskeyOps> | undefined;
/** How many requests for the script, each by its address, did not load it in this page. */
let opsNotLoaded = 0;
/**
 * THE ADDRESS THE SCRIPT IS ASKED FOR BY: the plain one until a request by it did not load the script, and after
 * `notLoaded` such requests the same file with that count as a query, which the node does not read. A browser may
 * keep a script's failed load by its address for as long as the document lives, and answer each later request for
 * that address with the kept failure, the network not asked: by another address it asks the network again. (So for
 * the script's own address; what the script imports is asked for by the addresses written in it.)
 * (The plain address is written ONCE in this script: the build writes the built file's name over it, vite.config.mts.)
 */
const opsAddress = (notLoaded: number): string => PASSKEY_OPS + (notLoaded ? `?again=${notLoaded}` : "");
/**
 * Loaded by its address, not through the bundler: see passkey/ops-entry.ts. FAILS where the script does not load, and
 * where it loads and leaves no operations. ONE LOAD AT A TIME: whoever asks while a load is open is answered by that
 * load, and once it has ended the next one who finds no operations in the page asks for the script again: BY ANOTHER
 * ADDRESS where the request before did not load it (`opsAddress`), and by the same where it loaded and left none, so
 * that a script that loaded is not loaded a second time. No timer asks: only the next one who needs the operations.
 */
const passkeyOps = (): Promise<PasskeyOps> =>
    (opsLoad ??= (async () => {
        if (!opsInPage())
            await import(/* @vite-ignore */ opsAddress(opsNotLoaded)).catch((e: unknown) => {
                opsNotLoaded += 1;
                throw e;
            });
        const ops = opsInPage();
        if (!ops) throw new Error("the passkey operations are not there");
        return ops;
    })().finally(() => {
        opsLoad = undefined;
    }));
const PASSKEY_OPS_FAILED = "the vault's passkey operations did not load, and nothing was done: load the page again";

const core = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
// Where this frame is, as far as storage goes (place.ts): the worker cannot look.
core.postMessage({ place: here(), epochs: epochs() });

/**
 * THE REQUESTS THE WORKER HOLDS (handed to it, and not answered by it yet), AND WHETHER THE WORKER FAILED: it did not
 * load, or something in it was thrown at nobody. The browser tells this page of either in one way (`onerror`), and
 * nothing then says which requests the worker still answers. So EACH REQUEST IT HOLDS IS ANSWERED `failed` AT THAT
 * MOMENT, and each that comes after is answered so at once and is not handed to it: none is left for Supervisor to
 * wait out. What the worker says after that is for a request that has its answer, and is not passed on.
 *
 * ONE REQUEST HAS MORE DONE FOR IT, WHETHER THE WORKER HELD IT AT THAT MOMENT OR IT COMES AFTER: the dock's sign-out
 * as an account, which this page then does itself, and answers in the same words (`signedOutByPage`). So each request
 * is kept WITH THE ACCOUNT IT SIGNS OUT OF THE DOCK, where it is such a sign-out: nothing says how far the worker came
 * with one it held (a worker whose script does not load did nothing for it), and what that sign-out takes away from
 * this place is safe to take away twice (keystore.ts `leftDockHere`: what is gone is not deleted again, and a locked
 * vault stays locked). The node is not asked a second time for it: this page asked as the request came (the listener
 * below), before the worker was handed it.
 */
const held = new Map<string, string | undefined>();
let workerFailed = false;
const WORKER_FAILED = "the vault's worker failed and answers nothing: load the page again";

/**
 * THE DOCK'S SIGN-OUT AS `account`, DONE BY THIS PAGE ITSELF for the request `id`, the worker having failed. WHAT THE
 * WORKER TAKES AWAY FROM THIS PLACE'S STORAGE FOR THAT SIGN-OUT, THIS PAGE TAKES AWAY (keystore.ts `leftDockHere`): the
 * account's signing key kept here and its grants, and its vault here is locked (`signedOutHere`, the one place either
 * sign-out does it); and the dock's grants kept here that carry a vault secret, whoever's (enter/kept.ts
 * `dropSecretGrants`). By the passkey operations' script, as the sign-in page's sign-out runs the same in a page
 * (`pk/forget-account`): this script holds none of it. WHAT THE SIGN-OUT ASKS OF THE NODE IS ASKED ALREADY, by the
 * listener below as the request came: nothing here asks it again.
 *
 * WITH THE WORKER FAILED, NOTHING ELSE IN THIS FRAME TAKES AWAY WHAT IS THE ACCOUNT'S HERE. What this page leaves of
 * it is judged afterwards by the account's epoch, which the listener below raises as the request comes. IN THE
 * VAULT'S OWN STORAGE: by a page of the vault as it starts (keystore.ts `forgetStaleKeys`: the key goes and the vault
 * is locked). IN STORAGE THE BROWSER KEEPS APART, where no page of the vault looks: by the worker of another frame
 * there. A grant that is behind goes as such a frame starts, and before a request of the key store's that it answers
 * (enter/kept.ts `dropFallenApart`, `dropFallen`); a key that is behind goes at a request to sign with it
 * (keystore.ts `signWithKept`).
 *
 * THE ANSWER IS THE ONE EVERY REQUEST HAS WITH THE WORKER FAILED, in the same words, whatever becomes of the taking
 * away: it says nothing of what went, and Supervisor goes on as where the vault did not say. THAT IS ALSO WHAT HAS
 * THE VAULT ASKED AGAIN: Supervisor notes the account as one whose key the vault did not say it forgot (Supervisor
 * host/sign-out.ts `vaultLeft`, `signOutOf`), and its sign-in page, as it starts as a page of its own, asks the vault
 * to forget each account so noted (sign-in/main.ts `retryAtStart`: `pk/forget-account`, which the frame under that
 * page answers in its page).
 *
 * WHEN THE ANSWER IS POSTED. Supervisor goes on with its sign-out at the answer, and that may be what takes this page
 * away; and Supervisor's own part of the sign-out is done only once it has the answer.
 * - THE OPERATIONS' SCRIPT IS IN THIS PAGE ALREADY: the taking away is done first, and the answer is posted once it
 *   has ended, also where it failed. What is waited for is this page's own store, and nothing of the node's. UNDER
 *   THE DOCK THIS IS THE ROAD OF A SIGN-OUT THAT COMES ONCE THE LOAD BEGUN AT THE WORKER'S FAILURE HAS ENDED
 *   (`core.onerror`). Nothing else puts the script in a page under the dock but an earlier sign-out by this page:
 *   what begins `pk/` is refused there (the listener below).
 * - IT IS NOT IN THE PAGE YET: THE ANSWER IS POSTED AT ONCE, and the taking away follows once the script has loaded.
 *   UNDER THE DOCK THIS IS THE ROAD OF A SIGN-OUT THE WORKER HELD AS IT FAILED, and of one that comes while the load
 *   begun at that failure is still open: it follows that one load (`passkeyOps`). The script comes from the network,
 *   and nothing but the browser ends a load that does not end: an answer that waited for it would hold up
 *   Supervisor's part for as long, and the dock's page waits less long than Supervisor does. Where the page is taken
 *   away before the script has loaded, or the script does not load, nothing is taken away from this place's storage,
 *   as where the taking away failed; the node is asked by then and the account's epoch is raised (the listener
 *   below), and what is kept for the account and judged by that epoch does not stand. Another account's grant is
 *   judged by its own. What comes after is the sign-in page's asking again, above, which takes away what the
 *   storage of the frame under that page holds (this frame's own storage, where the browser keeps none apart). So
 *   too where a worker that held the sign-out was ended at its failure with it half done.
 *
 * WHERE NOT ALL WAS TAKEN AWAY, THAT IS WARNED OF IN THE PAGE'S CONSOLE, ONCE, ON EITHER ROAD, in one sentence that
 * names the account, with what failed beside it: a part of the taking away itself, or the script's load (nothing
 * went then). On the first road it is warned of as the taking away ends, and the answer is posted in that same turn,
 * as where nothing failed. The answer says nothing of it on either road.
 */
const signedOutByPage = (id: string, account: string): void => {
    const answered = () => failed(id, WORKER_FAILED);
    const warned = (e: unknown) => console.warn(`vault: ${account} was signed out of the dock with the worker failed, and not all that this sign-out takes away here was taken away:`, e);
    const ops = opsInPage();
    if (ops) {
        void Promise.resolve()
            .then(() => ops.leftDockHere(account))
            .then(answered, (e: unknown) => {
                warned(e);
                answered();
            });
        return;
    }
    answered();
    void passkeyOps()
        .then((loaded) => loaded.leftDockHere(account))
        .catch(warned);
};

let runner: HTMLIFrameElement | undefined;

/**
 * THE WORKER FAILED. It is ended at that moment (`terminate`): its requests are answered by this page from here on,
 * and it is not left to go on with what it held. THE WALLED FRAME OF A SEALED MODULE LEAVES THE PAGE with it, as the
 * worker's own sign-out has it leave (sealed/runner-client.ts `dropRunner`): the frame works for the worker alone.
 * Then each request the worker held is answered, and the dock's sign-out as an account among them is done by this
 * page.
 *
 * AND THE PASSKEY OPERATIONS' SCRIPT IS ASKED FOR AT THIS MOMENT, where it is not in the page AND THE DOCK'S SIGN-OUT
 * CAN COME TO THIS FRAME (`underDock`): the page's own script, from its own host. Under another app's page, and
 * under Supervisor's own, no such sign-out comes, and the script is asked for by nobody at this moment (under
 * Supervisor's own page a request that begins `pk/` asks for it as it comes: the listener below). A dock's sign-out
 * as an account that comes once it has loaded is then taken away first and answered after (`signedOutByPage`); one
 * the worker held, and one that comes while the load is open, follow that same load. A LOAD THAT FAILS HERE IS SAID
 * BY NOBODY and thrown at nobody: a sign-out that waited for it warns of it in its own words, and one that comes
 * later asks for the script again, by another address where this request did not load it (`opsAddress`).
 */
core.onerror = () => {
    workerFailed = true;
    core.terminate();
    runner?.remove();
    runner = undefined;
    if (underDock() && !opsInPage()) void passkeyOps().catch(() => undefined);
    for (const [id, account] of held) {
        if (account === undefined) failed(id, WORKER_FAILED);
        else signedOutByPage(id, account);
    }
    held.clear();
};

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
    // (Nothing a worker that failed still says is acted on: no answer of its is passed on, and no frame is made for it.)
    if (workerFailed) return;
    if ("runner" in event.data) return sealedRunner(event.data);
    held.delete(event.data.id);
    post({ type: "vault-reply", ...event.data });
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
        const reply = (answer: object) => post({ type: "vault-reply", id: message.id, ...answer });
        if (message.service !== "supervisor" || window.parent !== window.top) {
            reply({ ok: false, code: "invalid-input", message: "not a request an app can make" });
            return;
        }
        // (Loaded by its address, not through the bundler: see passkey/ops-entry.ts. WHERE THEY DO NOT LOAD, THE
        // REQUEST IS ANSWERED `failed` AT THAT MOMENT, as each one after it is that finds them missing still.)
        void passkeyOps().then(
            ({ PasskeyError, passkeyOp }) =>
                passkeyOp(message.request).then(
                    (value) => reply({ ok: true, value }),
                    (e) =>
                        reply({
                            ok: false,
                            code: e instanceof PasskeyError ? e.code : "failed",
                            message: e instanceof Error ? e.message : String(e),
                        }),
                ),
            () => failed(message.id, PASSKEY_OPS_FAILED),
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
        const top = pageAtTop();
        if (top !== undefined && top !== originOf(String(message.request.app))) {
            post({ type: "vault-reply", id: message.id, ok: false, code: "invalid-input", message: "not the app this frame is under" });
            return;
        }
    }
    // THE PERSON SIGNED OUT OF THE DOCK as an account (keystore.ts `ks/left` with `account`; the check above held it
    // to the app at the top): every copy of that account's keys kept anywhere in this browser stops standing
    // (enter/epoch.ts), before the worker is told, so that what it drops here is judged by the new number too.
    // (SO WHERE THE BROWSER KEEPS THE RAISE: what it answers is not looked at here. Where the browser took no new
    // write, the worker is handed the epochs as they were, and the account's own grant and key kept in this place go
    // by the sign-out's own road all the same: keystore.ts `signedOutHere`.)
    // TAKEN FROM `host` ALONE, the service of Supervisor's own plugins, as the worker's door takes what begins `ks/`
    // (answer.ts): in another service's name it is no sign-out to this page either, on the worker's road or its own.
    const signedOut = message.service === "host" && leftDockAs(message.request) ? String(message.request.account) : undefined;
    if (signedOut !== undefined) {
        // AND THE NODE IS ASKED TO END WHAT IS IN TRANSIT AT THIS HOST (transit.ts `endInTransit`; gofractally/
        // psibase#3641). HERE, ONCE FOR THE REQUEST, BEFORE ANYTHING ELSE IS DONE FOR IT, AND NOT WAITED FOR: the one
        // place this sign-out asks it. The worker asks nothing of the node for it, and neither does this page's own
        // road (`signedOutByPage`). So the node is asked whatever becomes of the rest: the epoch's write, the worker,
        // the store, the operations' script. A request of this document's, which the browser is asked to let
        // outlive it.
        void endInTransit();
        raiseEpoch(signedOut);
    }
    if (workerFailed) {
        // (A worker that failed is handed nothing more: see `held`. The node above is asked and the epoch raised all
        // the same, and the dock's sign-out as an account is then this page's own to do.)
        if (signedOut === undefined) return failed(message.id, WORKER_FAILED);
        return signedOutByPage(message.id, signedOut);
    }
    held.set(message.id, signedOut);
    core.postMessage({
        id: message.id,
        service: message.service,
        account: message.account,
        request: message.request,
        epochs: epochs(),
    });
});

// Not framed by Supervisor: nothing to do here.
if (window.parent !== window) post({ type: "vault-ready" });
