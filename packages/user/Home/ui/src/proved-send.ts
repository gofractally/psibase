import { numberToMethod } from "../../../../../external/psio/js/src/compress-name";
import { accountName } from "../../../../shared-ui/lib/account-codec";
import { readSignedTransaction, readTransaction } from "../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { HOST_FRAME_ID } from "./carry";
import { deferAutomaticReload } from "./worker-updates";
import "./proved-send.css";

type Decision = "once" | "allow" | "deny";
type Result = { status: number; applied?: boolean; error?: string };
type Scope = { person: string; app: string; frame: HTMLIFrameElement; current(): boolean };
type Grant = Pick<Scope, "person" | "frame"> & { allow: boolean };
const refused = { status: 0, applied: false, error: "Home did not approve this transaction." };

/** What `forwardProof` says where the transaction did not leave this page, and where it left and no answer came. */
export const NOT_SENT = "Home did not send this transaction.";
export const NO_CONFIRMATION = "No confirmation. Check Activity before trying again.";

/**
 * ONE SIGNED TRANSACTION AS A FRAME HANDS IT, READ: its actions, each by the names of its sender, its service and its
 * method, and the size of its arguments. Undefined for anything else: not bytes that are their buffer's whole, none
 * or more than 16,384, not a signed transaction, no action, not one proof for each claim, an empty proof, a name
 * that does not read.
 */
export function readProof(bytes: unknown): { from: string; to: string; method: string; size: number }[] | undefined {
    if (!(bytes instanceof Uint8Array) || !bytes.length || bytes.length > 16384 ||
        !(bytes.buffer instanceof ArrayBuffer) || bytes.byteLength !== bytes.buffer.byteLength) return;
    try {
        const { transaction, proofs } = readSignedTransaction(bytes);
        const { actions, claims } = readTransaction(transaction);
        if (!actions.length || !proofs.length || proofs.length !== claims.length || proofs.some(p => !p.length)) return;
        return actions.map(a => {
            const from = accountName(a.sender);
            const to = accountName(a.service);
            const method = numberToMethod(a.method);
            if (!from || !to || !method) throw Error("Unknown action");
            return { from, to, method, size: a.rawData.length };
        });
    } catch { return; }
}

export function describeProof(bytes: unknown): string[] | undefined {
    return readProof(bytes)?.map(a => `@${a.from} → @${a.to} · ${a.method} (${a.size} ${a.size === 1 ? "byte" : "bytes"})`);
}

/**
 * `alive` IS ASKED TWICE, AND IS TOLD WHICH TIME IT IS: before the bytes leave this page (`send`), and as the frame's
 * answer arrives (`answer`). Where it says no, the send ends in words: not sent, or no confirmation. The desk of the
 * signed-in road answers both alike. A visitor's desk says yes to the answer however things stand by then (enroll.ts
 * `submit`, which says why).
 */
export function forwardProof(app: string, bytes: Uint8Array, alive: (at: "send" | "answer") => boolean, signal: AbortSignal, person?: string): Promise<Result> {
    const host = location.protocol + "//supervisor." + location.host.slice(location.host.indexOf(".") + 1);
    return new Promise((resolve) => {
        const { port1, port2 } = new MessageChannel();
        // The short wait is only for the frame to become ready. Once
        // forwarded, losing the reply is not evidence that the send failed.
        let sent = false;
        let timeout = window.setTimeout(cancel, 20000);
        const observe = new MutationObserver(send);
        function cancel() {
            finish({ status: 0, error: sent ? NO_CONFIRMATION : NOT_SENT });
        }
        function finish(result: Result) {
            clearTimeout(timeout);
            signal.removeEventListener("abort", cancel);
            observe.disconnect();
            port1.close();
            port2.close();
            resolve(result);
        }
        function send() {
            if (signal.aborted || !alive("send")) return cancel();
            const frame = document.getElementById(HOST_FRAME_ID);
            if (!(frame instanceof HTMLIFrameElement) || frame.src !== host + "/host.html" ||
                !frame.contentWindow || frame.dataset.ready !== "1") return;
            observe.disconnect();
            port1.onmessage = ({ data }) => {
                if (!alive("answer") || !Number.isInteger(data?.status) || !data.status) return cancel();
                finish({ status: data.status, applied: data.applied === true,
                    error: typeof data.error === "string" ? data.error : "" });
            };
            if (!(bytes.buffer instanceof ArrayBuffer)) return cancel();
            try {
                frame.contentWindow.postMessage({ type: "dock/submit-proved", app, person, signed: bytes },
                    host, [port2, bytes.buffer]);
                sent = true;
                clearTimeout(timeout);
                timeout = window.setTimeout(cancel, 100000);
            } catch { cancel(); }
        }
        signal.addEventListener("abort", cancel, { once: true });
        observe.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["data-ready"] });
        send();
    });
}

function confirmProof(scope: Scope, actions: string[], signal: AbortSignal): Promise<Decision | undefined> {
    return new Promise(resolve => {
        const dialog = document.createElement("dialog");
        dialog.id = "proved-send";
        dialog.setAttribute("aria-labelledby", "proved-title");
        function add<K extends keyof HTMLElementTagNameMap>(tag: K, text: string) {
            const item = document.createElement(tag);
            item.textContent = text;
            dialog.append(item);
            return item;
        }
        add("small", `Home · @${scope.person} · Request from @${scope.app}`);
        add("h2", "This app has signed a transaction using an outside key.").id = "proved-title";
        const more = add("details", "");
        const summary = document.createElement("summary");
        summary.textContent = "Learn more";
        more.append(summary);
        const explanation = document.createElement("p");
        explanation.textContent = "Normally, Supervisor builds a transaction and Vault signs it after the client plugins check that each action is permitted. This app built and signed the transaction outside those checks. Supervisor doesn’t know who controls the signing key.";
        const trust = document.createElement("p");
        trust.textContent = "Trust lets this open app send further signed transactions without asking. Revoke it in Settings → Apps. The app gets no Vault keys. You can check submissions in Activity.";
        more.append(explanation, trust);
        const list = add("ul", "");
        for (const action of actions) {
            const row = document.createElement("li");
            row.textContent = action;
            list.append(row);
        }
        const timer = window.setTimeout(cancel, 60000);
        function cancel() { finish(); }
        function finish(answer?: Decision) {
            clearTimeout(timer);
            signal.removeEventListener("abort", cancel);
            dialog.close();
            dialog.remove();
            resolve(answer);
        }
        for (const [choice, label] of [["deny", "Don’t allow"], ["once", "Allow once"], ["allow", "Trust until closed"]] as const) {
            const button = add("button", label);
            button.type = "button";
            button.dataset.proof = choice;
            button.autofocus = choice === "deny";
            button.addEventListener("click", event => {
                if (event.isTrusted && scope.current() && !signal.aborted) finish(choice);
            });
        }
        dialog.oncancel = cancel;
        signal.addEventListener("abort", cancel, { once: true });
        document.body.append(dialog);
        dialog.showModal();
    });
}

export function proofDesk(ask = confirmProof, send = forwardProof) {
    const grants = new Map<string, Grant>();
    const watched = new WeakSet<HTMLIFrameElement>();
    let busy: { scope: Scope; lifetime: AbortController } | undefined;
    function forget(frame?: HTMLIFrameElement) {
        if (!frame || busy?.scope.frame === frame) busy?.lifetime.abort();
        for (const [app, g] of grants) if (!frame || frame === g.frame) grants.delete(app);
    }
    function revoke(app: string) {
        if (busy?.scope.app === app) busy.lifetime.abort();
        grants.delete(app);
    }
    function check() {
        if (busy && !busy.scope.current()) busy.lifetime.abort();
    }
    async function request(scope: Scope, bytes: unknown): Promise<Result> {
        const { app, person, frame } = scope;
        if (busy || !person || !scope.current() || !(bytes instanceof Uint8Array)) return refused;
        const prior = grants.get(app);
        const allowed = prior?.person === person && prior.frame === frame ? prior.allow : undefined;
        if (allowed === false) return refused;
        const actions = describeProof(bytes);
        if (!actions) return refused;
        const lifetime = new AbortController();
        const { signal } = lifetime;
        busy = { scope, lifetime };
        deferAutomaticReload(signal);
        const current = () => !signal.aborted && scope.current();
        try {
            if (!watched.has(frame)) {
                watched.add(frame);
                frame.addEventListener("load", () => {
                    watched.delete(frame);
                    forget(frame);
                }, { once: true });
            }
            const decision = allowed ? "once" : await ask(scope, actions, signal);
            if (!decision || !current()) return refused;
            if (decision !== "once") grants.set(app, { person, frame, allow: decision === "allow" });
            if (decision === "deny") return refused;
            return await send(app, bytes, current, signal, person);
        } finally {
            lifetime.abort();
            busy = undefined;
        }
    }
    // The dock has already matched this window and origin to its page registry.
    // Recheck the same document and signed-in person when the prompt returns.
    function receive(event: MessageEvent, app: string, frame: HTMLIFrameElement,
        signedIn: () => string | null | undefined, eligible: () => boolean) {
        if (event.data?.dock !== 1 || event.data.type !== "submit-signed" || event.ports.length !== 1) return false;
        const [port] = event.ports;
        const person = signedIn() ?? "";
        const current = () => window === window.top && !!person && person === signedIn() &&
            frame.isConnected && !frame.inert && event.source === frame.contentWindow && eligible();
        void request({ person, app, frame, current }, event.data.signed)
            .then(reply => port.postMessage(reply), () => port.postMessage({ status: 0 }))
            .finally(() => port.close());
        return true;
    }
    return { check, forget, revoke, request, receive, rows: (user: string) =>
        Array.from(grants, ([app, grant]) => ({ app, ...grant })).filter(g => g.person === user && g.frame.isConnected) };
}
