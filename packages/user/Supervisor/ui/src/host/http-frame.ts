import { profileRequest, scopePolicy } from "./github-policy";
import { onDevice } from "./on-device";
import { desktopSupervisor, checkLocalAI, type LocalAccess } from "./desktop-ai";
import type { OutsideFor } from "./outside-client";
import type { VaultAnswer } from "../vault-client";
import { checkedInput, checkedPolicy, HTTP_TIMEOUT, record, validId, validName, type HttpInput, type HttpPolicy, type HttpResult } from "./http-policy";

export type CredentialDoor = (request: string, who: OutsideFor, signal: AbortSignal) => Promise<string>;
type Transport = (policy: HttpPolicy, input: HttpInput, secret: string, signal: AbortSignal, local?: LocalAccess) => Promise<HttpResult>;
type Trust = {
    vault: (op: object) => Promise<VaultAnswer>;
    show: (who: OutsideFor, ticket: string) => Promise<void>;
    send: Transport;
    device?: typeof onDevice;
};
const denied = (): never => {
    throw Error("This HTTP connection is unavailable or outside its approved scope.");
};
const states = new Set(["ready", "missing", "pending", "declined", "expired", "exhausted"]);

// Only the plugin's broker-stamped service and the initiating page can
// select a connection. Never forward an arbitrary Vault operation or reply.
export function makeCredentialDoor({ vault, show, send, device = onDevice }: Trust): CredentialDoor {
    const inFlight = new Map<string, Map<string, AbortController>>();
    return async (text, who, signal) => {
        let req: unknown;
        try {
            req = JSON.parse(text);
        } catch {
            return denied();
        }
        if (!record(req) || !who.chain || !who.user || !who.via || !who.app) return denied();
        // An independent, keyless transport. No HTTP destination or Vault key
        // is involved. Only the installed AI plugin may make this call.
        if (req.action === "onDevice") {
            if (who.via !== "ai" || !record(req.request) || text.length > 65536) return denied();
            const { action, input } = req.request;
            if (action === "status" && who.app === "ai") return device({ action }, signal);
            if (action === "infer" && who.app !== "ai" && record(input) && input.model === "apple-on-device" &&
                Array.isArray(input.messages) && !("tools" in input))
                return device({ action, input }, signal);
            return denied();
        }
        if (!validName(req.name)) return denied();
        const { name, action, ticket, job, version } = req;
        const owner = who.via === who.app;
        const scope = JSON.stringify([who.chain, who.user, who.via, name]);
        const key = JSON.stringify([who.app, job ?? crypto.randomUUID()]);
        const ask = async (fields: object) => {
            signal.throwIfAborted();
            const answer = await vault({ op: "ks/http-credential", account: who.user, app: who.via, caller: who.app, request: { name, ...fields } });
            signal.throwIfAborted();
            if (!answer.ok && answer.code === "locked") throw Error("Unlock Vault to use this connection.");
            const v = answer.value;
            if (!answer.ok || !record(v) || v.name !== name || typeof v.state !== "string" || !states.has(v.state)) return denied();
            return v;
        };
        const status = (v: Record<string, unknown>) =>
            JSON.stringify({
                state: v.state,
                ready: v.state === "ready",
                pending: v.state === "pending",
                version: validId(v.version) ? v.version : undefined,
                policy: v.policy ? checkedPolicy(v.policy) : undefined,
                remaining: Number.isSafeInteger(v.remaining) ? v.remaining : undefined,
            });
        if (action === "setup") {
            if (!owner || !validId(ticket) || (req.reuse !== undefined && typeof req.reuse !== "boolean")) return denied();
            const result = await ask({ action, ticket, policy: scopePolicy(who.via, name, checkedPolicy(req.policy), !!req.reuse), ...(req.reuse ? { reuse: true } : {}) });
            if (result.state === "pending") await show(who, ticket);
            return status(result);
        }
        if (action === "status") {
            if (ticket != null && (!owner || !validId(ticket))) return denied();
            return status(await ask(ticket == null ? { action } : { action, ticket }));
        }
        if (action === "forget") {
            if (!owner) return denied();
            await ask({ action });
            for (const controller of inFlight.get(scope)?.values() ?? []) controller.abort();
            return "{}";
        }
        if (job != null && !validName(job)) return denied();
        if (action === "cancel") {
            if (!job) return denied();
            // An owner can also stop delegated requests when revoking
            // a grant. A delegated caller can only cancel its own job.
            const jobs = inFlight.get(scope);
            if (owner && jobs) {
                for (const [id, controller] of jobs) if (JSON.parse(id)[1] === job) controller.abort();
            } else jobs?.get(key)?.abort();
            return "{}";
        }
        if (action !== "request" || !validId(version)) return denied();
        const jobs = inFlight.get(scope) ?? new Map<string, AbortController>();
        if (jobs.has(key) || jobs.size >= 32) return denied();
        const controller = new AbortController();
        jobs.set(key, controller);
        inFlight.set(scope, jobs);
        const bound = AbortSignal.any([signal, controller.signal, AbortSignal.timeout(HTTP_TIMEOUT)]);
        try {
            // Check before charging. Vault checks the version again when it
            // atomically consumes a use. Replacing a key invalidates old calls.
            const before = await ask({ action: "status" });
            if (before.state !== "ready" || before.version !== version) return denied();
            const policy = checkedPolicy(before.policy);
            scopePolicy(who.via, name, policy);
            if (!owner && !policy.delegated) return denied();
            const input = checkedInput(policy, req);
            // The broker stamps the provider and initiating app. The plugin
            // cannot request the desktop transport or turn a key into a local
            // request. Validate its exact route before spending a Vault use.
            const local = who.via === "ai" && name === "ai-loopback" && desktopSupervisor()
                ? owner ? "discovery" : "inference"
                : undefined;
            if (local) checkLocalAI(policy, input, local);
            // Account identity stays with the connector, even when a
            // repository grant allows other apps to fetch or push.
            if (profileRequest(policy, input) && (!owner || who.via !== "github" || !name.startsWith("github-"))) return denied();
            bound.throwIfAborted();
            const grant = await ask({ action: "use", version });
            if (
                grant.state !== "ready" ||
                grant.version !== version ||
                typeof grant.secret !== "string" ||
                JSON.stringify(checkedPolicy(grant.policy)) !== JSON.stringify(policy)
            )
                return denied();
            bound.throwIfAborted();
            try {
                if (local && grant.secret !== "") return denied();
                const reply = local ? await send(policy, input, "", bound, local) : await send(policy, input, grant.secret, bound);
                bound.throwIfAborted();
                return JSON.stringify(reply);
            } catch {
                throw Error(
                    bound.aborted ? "The HTTP request was cancelled or timed out." : "The HTTP request failed. Check the destination and browser access.",
                );
            }
        } finally {
            jobs.delete(key);
            if (!jobs.size) inFlight.delete(scope);
        }
    };
}

// A fresh network-only document and private reply port for each granted
// request. No credential is sent to a plugin, the shared worker, or Home.
const transport: Transport = (policy, input, secret, signal, local) =>
    new Promise((resolve, reject) => {
        const frame = document.createElement("iframe");
        frame.hidden = true;
        const { port1, port2 } = new MessageChannel();
        const finish = (result?: HttpResult) => {
            clearTimeout(loading);
            signal.removeEventListener("abort", abort);
            port1.close();
            frame.remove();
            if (result) resolve(result);
            else reject(Error("HTTP request failed."));
        };
        const abort = () => {
            port1.postMessage("abort");
            finish();
        };
        const loading = setTimeout(abort, 15000);
        signal.addEventListener("abort", abort, { once: true });
        port1.onmessage = ({ data }) => finish(data?.ok === true ? data.result : undefined);
        port1.onmessageerror = () => finish();
        frame.onerror = () => finish();
        frame.onload = () => {
            clearTimeout(loading);
            frame.onload = null;
            try {
                if (!frame.contentWindow) return finish();
                frame.contentWindow.postMessage({ psibaseHttp: 1, policy, input, secret, local }, location.origin, [port2]);
            } catch {
                finish();
            }
        };
        frame.src = "/outside.html";
        document.body.appendChild(frame);
    });

export const credentials = makeCredentialDoor({
    vault: async (op) => (await import("../vault-client")).vaultRequest("host", "host", op),
    show: async ({ app, user }, ticket) => {
        const { siblingUrl } = await import("@psibase/common-lib");
        window.parent.postMessage({ type: "psibase-http-setup", app, user, ticket }, new URL(siblingUrl(null, "home", "/")).origin);
    },
    send: transport,
});
