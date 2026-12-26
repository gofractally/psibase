import { accountRoutes, checkAccountRequest, profileRequest } from "./github-policy";

// Rules shared by the supervisor frame and its network-only child.
// An app selects a stored policy by name and version. It never supplies
// an absolute request URL, credentials, a redirect policy or a proxy.
export type Route = { method: string; path: string; prefix?: boolean };
export type HttpPolicy = {
    label: string;
    origin: string;
    auth: "bearer" | "x-api-key" | "none";
    delegated: boolean;
    routes: Route[];
    expires?: number;
    maxCalls?: number;
};
export type HttpInput = { method: string; path: string; headers?: Record<string, string>; body?: string };
export type HttpResult = { status: number; headers: Record<string, string>; body: string };
export const HTTP_LIMIT = 12 << 20;
export const HTTP_TIMEOUT = 600_000;
export const validName = (s: unknown): s is string => typeof s === "string" && /^[a-z0-9][a-z0-9._-]{0,63}$/.test(s);
export const validId = (s: unknown): s is string => typeof s === "string" && /^[a-f0-9]{32}$/.test(s);
const verbs = new Set(["GET", "POST", "PUT", "PATCH", "DELETE"]);
const contentTypes = new Set(["application/json", "application/json; charset=utf-8", "text/plain", "application/x-www-form-urlencoded"]);
const bad = (): never => {
    throw Error("This request is outside the HTTP connection policy.");
};
export const record = (x: unknown): x is Record<string, unknown> => !!x && typeof x === "object" && !Array.isArray(x);
function pathOnly(path: unknown, route = false): string {
    if (typeof path !== "string" || path.length > 4096 || !/^\/[\x21-\x7e]*$/.test(path) || /[#\\]/.test(path)) return bad();
    const raw = path.split("?")[0];
    if ((route && path !== raw) || raw.includes("//") || /%(?![\da-f]{2})/i.test(path)) return bad();
    let decoded;
    try {
        decoded = decodeURIComponent(raw);
    } catch {
        return bad();
    }
    // Encoded separators are valid in branch names. Never match on a
    // decoded prefix, and reject traversal even across such separators.
    // eslint-disable-next-line no-control-regex -- Reject decoded control bytes in paths.
    if (/[\\?#%;\x00-\x1f\x7f]/.test(decoded) || decoded.includes("//") || decoded.split("/").some((part) => part === "." || part === "..")) return bad();
    return raw;
}
export function checkedPolicy(raw: unknown): HttpPolicy {
    if (
        !record(raw) ||
        typeof raw.origin !== "string" ||
        typeof raw.label !== "string" ||
        !raw.label.trim() ||
        raw.label.length > 160 ||
        // eslint-disable-next-line no-control-regex -- Approval labels must not contain control bytes.
        /[\x00-\x1f\x7f\u202a-\u202e\u2066-\u2069]/.test(raw.label) ||
        typeof raw.delegated !== "boolean" ||
        !(raw.auth === "bearer" || raw.auth === "x-api-key" || raw.auth === "none") ||
        !Array.isArray(raw.routes) ||
        raw.routes.length < 1 ||
        raw.routes.length > 32
    )
        return bad();
    const url = new URL(raw.origin);
    if (raw.origin !== url.origin || url.origin === "null" || url.username || url.password || url.hostname.endsWith(".")) return bad();
    const local = ["localhost", "127.0.0.1"].includes(url.hostname) && !!url.port;
    if (url.protocol !== "https:" && !(url.protocol === "http:" && local && raw.auth === "none")) return bad();
    if (!local && (!/^[a-z0-9-]+(?:\.[a-z0-9-]+)+$/.test(url.hostname) || /\.\d+$/.test(url.hostname))) return bad();
    const routes = raw.routes.map((r) => {
        if (!record(r) || typeof r.method !== "string" || !verbs.has(r.method) || (r.prefix !== undefined && typeof r.prefix !== "boolean")) return bad();
        const path = pathOnly(r.path, true);
        if (path.includes("%")) return bad();
        return { method: r.method, path, ...(r.prefix === true ? { prefix: true } : {}) };
    });
    const policy: HttpPolicy = { label: raw.label, origin: raw.origin, auth: raw.auth, delegated: raw.delegated, routes };
    for (const field of ["expires", "maxCalls"] as const) {
        const n = raw[field];
        if (n !== undefined) {
            if (typeof n !== "number" || !Number.isSafeInteger(n) || n < 1 || (field === "maxCalls" && n > 1_000_000)) return bad();
            policy[field] = n;
        }
    }
    return policy;
}
export function checkedInput(policy: HttpPolicy, input: unknown): HttpInput {
    if (!record(input) || typeof input.path !== "string" || typeof input.method !== "string") return bad();
    const { method, path } = input;
    const p = pathOnly(path);
    const account = accountRoutes(policy);
    if (!account && !policy.routes.some((r) => r.method === method && (p === r.path || (r.prefix && p.startsWith(r.path.endsWith("/") ? r.path : r.path + "/")))))
        return bad();
    const url = new URL(path, policy.origin);
    if (url.origin !== policy.origin || url.pathname !== p || url.hash || url.username || url.password) return bad();
    const headers: Record<string, string> = {};
    if (input.headers !== undefined) {
        if (!record(input.headers)) return bad();
        for (const [k, v] of Object.entries(input.headers)) {
            const key = k.toLowerCase();
            if (
                !["accept", "content-type", "x-github-api-version", "anthropic-version"].includes(key) ||
                Object.hasOwn(headers, key) ||
                typeof v !== "string" ||
                !/^[-\x20-\x7e]{1,256}$/.test(v) ||
                (key === "content-type" && !contentTypes.has(v.toLowerCase()))
            )
                return bad();
            headers[key] = v;
        }
    }
    const body = input.body;
    if (body !== undefined && (typeof body !== "string" || (method === "GET" && body !== "") || new TextEncoder().encode(body).length > HTTP_LIMIT))
        return bad();
    if (method !== "GET" && !headers["content-type"]) headers["content-type"] = "application/json";
    const result = { method, path, headers, ...(method !== "GET" && typeof body === "string" ? { body } : {}) };
    if (account) checkAccountRequest(policy, result);
    else profileRequest(policy, result);
    return result;
}
