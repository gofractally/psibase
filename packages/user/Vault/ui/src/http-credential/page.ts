// A dedicated Vault document that trusts no app frame or URL for the details
// of a request. The random ticket in the fragment only locates the request
// saved by the host. Both the decision and the secret stay on this origin.
import { epochs } from "../enter/epoch";
import { here } from "../place";
import type { Decision, Policy } from "./access";

const ticket = location.hash.slice(1);
history.replaceState(null, "", location.pathname);
const home = location.protocol + "//home." + location.host.slice(location.host.indexOf(".") + 1);
const framed = window !== window.top;
const $ = (id: string) => document.getElementById(id)!;
const value = (id: string) => $(id) as HTMLInputElement;
const save = $("save") as HTMLButtonElement;
const cancel = $("decline") as HTMLButtonElement;
const secret = value("credential");
const calls = value("limit");
const duration = $("duration") as HTMLSelectElement;
const text = (id: string, s: string) => {
    $(id).textContent = s;
};
type Review = { nonce: string; account: string; app: string; name: string; policy: Policy; replace: boolean; reuse?: boolean; addedRead?: boolean; remaining?: number };
let review: Review | undefined;
let worker: Worker;
let ended = false;
let busy = false;

function finish(message: string) {
    ended = true;
    secret.value = "";
    save.disabled = true;
    worker?.terminate();
    $("review").hidden = true;
    text("status", message);
    if (framed) window.parent.postMessage({ type: "vault-http-done" }, home);
    else window.close();
}
function send(request: Decision) {
    worker.postMessage({ request, place: here(), epochs: epochs() });
}
function decline() {
    if (busy || ended) return;
    if (!review) return finish("Connection cancelled.");
    busy = cancel.disabled = save.disabled = true;
    secret.value = "";
    send({ action: "decline", ticket, nonce: review.nonce });
}
function approve() {
    if (!review || busy || ended) return;
    const { policy, nonce } = review;
    if (review.reuse) {
        busy = cancel.disabled = save.disabled = true;
        send({ action: "extend", ticket, nonce });
        text("status", "Saving in Vault…");
        return;
    }
    const expires = Math.min(policy.expires ?? Infinity, Number(duration.value) ? Date.now() + Number(duration.value) : Infinity);
    if (!document.querySelector("form")!.reportValidity()) return;
    busy = cancel.disabled = save.disabled = true;
    send({
        action: "approve",
        ticket,
        nonce,
        secret: secret.value.trim(),
        ...(calls.value ? { maxCalls: calls.valueAsNumber } : {}),
        ...(isFinite(expires) ? { expires } : {}),
    });
    secret.value = "";
    text("status", "Saving in Vault…");
}
const keyLabels: Record<string, string> = {
    "https://api.openai.com": "OpenAI API key",
    "https://api.anthropic.com": "Anthropic Claude API key",
    "https://generativelanguage.googleapis.com": "Google Gemini API key",
    "https://api.x.ai": "xAI Grok API key",
};

function render(r: Review) {
    review = r;
    const { account, app, policy, replace } = r;
    const label = policy.token?.label ?? keyLabels[policy.origin] ?? "API key";
    const keyless = policy.auth === "none";
    text("account", "@" + account);
    text("title", "Allow @" + app + " to connect?");
    text("origin", policy.origin);
    text("auth", keyless ? "No credential will be sent." : policy.auth === "bearer" ? "Authorization · Bearer" : "X-API-Key");
    text("reason", policy.label);
    text("count", "(" + policy.routes.length + ")");
    text(
        "delegation",
        policy.delegated
            ? "@" + app + " can also make requests for apps you approve."
            : "Only @" + app + " can use this connection.",
    );
    $("routes").replaceChildren(
        ...policy.routes.map((route) => {
            const p = document.createElement("div");
            p.textContent = route.method + " " + route.path + (route.prefix ? " (including subpaths)" : "");
            return p;
        }),
    );
    if (r.reuse) {
        text("title", r.addedRead ? "Expand access for @" + app + "?" : "Allow @ai to list models?");
        const route = "GET " + policy.routes.at(-1)!.path;
        text("reason", "Add " + route + (keyless ? " to this local connection." : " using your saved " + (r.addedRead ? "token." : "key.")));
        if (r.addedRead) {
            $("reason").classList.add("addition");
            text("delegation", "Only @" + app + " can use this new request. Existing permissions stay the same.");
        }
        const expires = policy.expires ? "Access ends " + new Date(policy.expires).toLocaleString() + "." : "Access continues until revoked.";
        const limit = r.remaining === undefined
            ? "No request limit."
            : r.remaining + (r.remaining === 1 ? " request left." : " requests left.") + (r.addedRead ? " This request counts toward the limit." : " Listing models counts toward this limit.");
        text("saved-limits", expires + " " + limit);
        $("saved-limits").hidden = false;
        document.querySelector("form")!.hidden = true;
        text("save", r.addedRead ? "Allow request" : "Allow model list");
        $("review").hidden = false;
        text("status", "");
        save.disabled = false;
        return;
    }
    text("key-label", label);
    secret.placeholder = policy.token ? "Paste your token" : "Paste your API key";
    if (policy.token) text("hint", "Use a token beginning with " + policy.token.prefix + ". Vault encrypts it on this device.");
    if (policy.origin === "https://api.anthropic.com" && policy.auth === "x-api-key") {
        text(
            "hint",
            "Claude requires direct browser access. Connecting lets your browser send the key and requests directly to Anthropic. Vault encrypts the key on this device.",
        );
    }
    $("entry").hidden = keyless;
    secret.required = !keyless;
    calls.max = String(policy.maxCalls ?? 1000000);
    calls.value = policy.maxCalls ? String(policy.maxCalls) : "";
    calls.required = !!policy.maxCalls;
    $("warning").hidden = !replace;
    if (policy.expires) {
        text("default-end", "At expiry");
        $("expiry").hidden = false;
        text("expiry", "Access ends no later than " + new Date(policy.expires).toLocaleString() + ".");
        for (const opt of Array.from(duration.options)) {
            if (+opt.value > 0 && Date.now() + Number(opt.value) >= policy.expires) opt.disabled = true;
        }
    }
    text("status", "");
    text("save", keyless ? "Allow" : replace ? "Replace" : framed ? "Connect & return" : "Connect");
    $("review").hidden = false;
    save.disabled = false;
    if (!keyless && !matchMedia("(pointer: coarse)").matches) secret.focus({ preventScroll: true });
}
function begin() {
    // CSP further restricts frame-ancestors to Home. If the browser provides
    // an ancestor list, independently check the single permitted parent.
    const ancestors = location.ancestorOrigins;
    cancel.onclick = decline;
    if (!/^[0-9a-f]{32}$/.test(ticket) || (framed && (window.parent !== window.top || (ancestors?.length && ancestors[0] !== home)))) {
        text("status", "Open this request from Home.");
        return;
    }
    worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
    const until = Date.now() + 30000;
    const request = () => send({ action: "show", ticket });
    worker.onmessage = ({ data }) => {
        if (data.error) {
            text("status", data.error);
            busy = cancel.disabled = false;
            save.disabled = !review;
            return;
        }
        if (data.result?.done) return finish("You can close this window.");
        if (data.result?.nonce) return render(data.result);
        if (review || Date.now() >= until) return finish("This request has expired.");
        setTimeout(request, 250);
    };
    worker.onerror = () => finish("Vault could not open this connection.");
    save.onclick = approve;
    document.querySelector("form")!.onsubmit = (ev) => {
        ev.preventDefault();
        approve();
    };
    window.addEventListener("keydown", (ev) => {
        if (ev.key === "Escape") decline();
    });
    window.addEventListener("message", (ev) => {
        if (framed && ev.origin === home && ev.source === window.parent && ev.data?.type === "vault-http-cancel") decline();
    });
    window.addEventListener("pagehide", () => {
        secret.value = "";
        worker.terminate();
    });
    request();
}
begin();
