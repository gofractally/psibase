import { checkedInput, checkedPolicy, HTTP_LIMIT, HTTP_TIMEOUT, type HttpResult } from "./http-policy";

export async function credentialFetch(
    policy: unknown,
    input: unknown,
    key: unknown,
    signal: AbortSignal,
    send: typeof fetch = fetch,
): Promise<HttpResult> {
    const bound = checkedPolicy(policy);
    const { path, method, headers, body } = checkedInput(bound, input);
    if (typeof key !== "string" || (bound.auth !== "none" ? !/^[\x21-\x7e]{1,8192}$/.test(key) : !!key)) throw Error("Invalid credential.");
    const attached = new Headers(headers);
    if (bound.auth === "bearer") attached.set("Authorization", "Bearer " + key);
    if (bound.auth === "x-api-key") attached.set("x-api-key", key);
    // Only the trusted transport opts into Anthropic's browser API, and
    // only for explicit Messages and Models routes reviewed in Vault.
    const endpoint = method === "GET" ? path.split("?")[0] : path;
    if (
        bound.origin === "https://api.anthropic.com" &&
        bound.auth === "x-api-key" &&
        ((method === "POST" && endpoint === "/v1/messages") || (method === "GET" && endpoint === "/v1/models")) &&
        bound.routes.some((route) => route.method === method && route.path === endpoint && !route.prefix)
    ) {
        attached.set("anthropic-dangerous-direct-browser-access", "true");
        attached.set("anthropic-version", "2023-06-01");
    }
    const response = await send(new URL(path, bound.origin), {
        method,
        body,
        headers: attached,
        mode: "cors",
        credentials: "omit",
        redirect: "error",
        cache: "no-store",
        referrerPolicy: "no-referrer",
        signal: AbortSignal.any([signal, AbortSignal.timeout(HTTP_TIMEOUT)]),
    });
    const reader = response.body?.getReader();
    const decoder = new TextDecoder("utf-8", { fatal: true });
    let size = 0;
    const parts: string[] = [];
    try {
        if (reader)
            for (;;) {
                const { done, value } = await reader.read();
                if (done) break;
                if ((size += value.byteLength) > HTTP_LIMIT) throw Error("HTTP reply too large.");
                parts.push(decoder.decode(value, { stream: true }));
            }
        parts.push(decoder.decode());
    } catch {
        await reader?.cancel().catch(() => {});
        throw Error("HTTP reply exceeds the limit or is unreadable.");
    }
    const visible: Record<string, string> = {};
    for (const h of ["content-type", "link", "retry-after", "x-ratelimit-remaining", "x-ratelimit-reset"]) {
        const v = response.headers.get(h);
        if (v && v.length <= 8192) visible[h] = v;
    }
    const result = { status: response.status, headers: visible, body: parts.join("") };
    // A destination is trusted with the key by the person. Block accidental
    // reflection in an error body or response header as a second precaution.
    if (key && (result.body.includes(key) || Object.values(visible).some((v) => v.includes(key)))) throw Error("Credential reflected.");
    return result;
}
