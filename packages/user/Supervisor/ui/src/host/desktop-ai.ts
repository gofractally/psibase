// These adapters run downstream of makeCredentialDoor, never as page RPC
// handlers. Swift independently checks the configured network, frame origin,
// top-level Home and native consent before servicing a hosted request.
import { checkedInput, checkedPolicy, HTTP_LIMIT, HTTP_TIMEOUT, record, type HttpInput, type HttpPolicy, type HttpResult } from "./http-policy";

type AppleRequest = { action: "status" } | { action: "infer"; input: Record<string, unknown> };
export type LocalAccess = "discovery" | "inference";
type NativeWindow = Window & {
    readonly __psibaseHostedAI?: boolean;
    webkit?: { messageHandlers?: { psibaseAI?: { postMessage(request: object): Promise<unknown> } } };
};

export function desktopSupervisor(): boolean {
    if (typeof window === "undefined") return false;
    if (location.origin === "https://supervisor.pside.test") return true;
    const native = window as NativeWindow;
    if (native.__psibaseHostedAI !== true || location.protocol !== "https:" || window.parent === window) return false;
    const [app, ...root] = location.hostname.split(".");
    return app === "supervisor" && root.length > 0 &&
        root.every((part) => /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/.test(part)) &&
        typeof native.webkit?.messageHandlers?.psibaseAI?.postMessage === "function";
}
const failure = () => Error("The desktop AI connection is unavailable.");
const size = (text: string) => new TextEncoder().encode(text).length;

// One invocation, one reply. A timeout or cancellation discards any late
// result. Never resend a prompt over fetch or the Safari extension.
async function invoke(page: "/host.html" | "/outside.html", request: object, signal: AbortSignal, timeout: number) {
    signal.throwIfAborted();
    if (!desktopSupervisor() || location.pathname !== page || window.parent === window) throw failure();
    if (page === "/outside.html" &&
        (window.parent.location.origin !== location.origin || window.parent.location.pathname !== "/host.html")) throw failure();
    const handler = (window as NativeWindow).webkit?.messageHandlers?.psibaseAI;
    if (typeof handler?.postMessage !== "function") throw failure();

    return new Promise<unknown>((resolve, reject) => {
        const finish = (result?: unknown) => {
            clearTimeout(timer);
            signal.removeEventListener("abort", stop);
            if (result === undefined || signal.aborted) reject(failure());
            else resolve(result);
        };
        const stop = () => finish();
        const timer = setTimeout(stop, timeout);
        signal.addEventListener("abort", stop, { once: true });
        try {
            handler.postMessage(request).then(finish, stop);
        } catch {
            stop();
        }
    });
}

export async function desktopApple(request: AppleRequest, signal: AbortSignal): Promise<string> {
    const data = await invoke("/host.html", request, signal, request.action === "status" ? 6500 : 90_000);
    if (!record(data)) throw failure();
    // The AI plugin accepts only known native diagnostics and normalizes
    // chat replies. A native exception is not a valid model response.
    if ("error" in data) {
        if (typeof data.error !== "string" || data.error.length > 1024) throw failure();
        return JSON.stringify({ error: data.error });
    }
    if (request.action === "status" ? typeof data.available !== "boolean" : !record(data.reply)) throw failure();
    const text = JSON.stringify(data);
    if (size(text) > 1_048_576) throw failure();
    return text;
}

export function checkLocalAI(policy: HttpPolicy, input: HttpInput, access: LocalAccess) {
    const { path, method, headers, body } = input;
    // checkedPolicy has already enforced an exact canonical URL and valid port.
    if (policy.auth !== "none" || !policy.delegated || !/^http:\/\/(?:127\.0\.0\.1|localhost):[1-9]\d{0,4}$/.test(policy.origin) ||
        !policy.routes.some((r) => !r.prefix && r.method === method && r.path === path)) throw failure();
    if (Object.entries(headers ?? {}).some(([k, v]) => k !== "content-type" || v !== "application/json")) throw failure();
    if (method === "GET" && access === "discovery" &&
        ["/v1/models", "/api/v1/models", "/api/ps"].includes(path)) return;
    if (method !== "POST" || !body) throw failure();
    let payload: unknown;
    try {
        payload = JSON.parse(body);
    } catch {
        throw failure();
    }
    if (!record(payload) || typeof payload.model !== "string" || !payload.model) throw failure();
    if (access === "inference" && path === "/v1/chat/completions" && Array.isArray(payload.messages) &&
        (payload.stream === undefined || payload.stream === false)) return;
    if (access === "discovery" && path === "/api/show" && Object.keys(payload).length === 1) return;
    throw failure();
}

// Only the existing private one-shot credential port enters this function.
// Re-check the Vault policy in the network child before crossing into WebKit.
export async function desktopLocal(raw: unknown, input: unknown, key: unknown, access: unknown, signal: AbortSignal): Promise<HttpResult> {
    if (key !== "" || (access !== "discovery" && access !== "inference")) throw failure();
    const policy = checkedPolicy(raw);
    const request = checkedInput(policy, input);
    checkLocalAI(policy, request, access);
    const { method, path, body } = request;
    const message = { action: "local", origin: policy.origin, method, path, ...(method === "POST" ? { body } : {}) };
    const response = await invoke("/outside.html", message, signal, HTTP_TIMEOUT);
    if (!record(response) || "error" in response || !record(response.headers)) throw failure();
    const type = response.headers["content-type"];
    const status = response.status;
    if (typeof status !== "number" || !Number.isInteger(status) || status < 200 || status >= 600 || (status >= 300 && status < 400) ||
        typeof type !== "string" || !/^[\x20-\x7e]{0,8192}$/.test(type) ||
        typeof response.body !== "string" || size(response.body) > HTTP_LIMIT) throw failure();
    return { status, headers: { "content-type": type }, body: response.body };
}
