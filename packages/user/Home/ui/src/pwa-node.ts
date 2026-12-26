/**
 * A local full node already gives the browser the best connection. This is a display hint only.
 * Both node implementations stamp fresh replies with a block number and an ID beginning with
 * that number. Require both on the same direct reply, so a local dev server, stale cache or
 * light proxy alone cannot suppress the offer. PsiDE's private WebKit gateway uses its own host.
 */
export const localFullNode = (hostname: string, reply: Pick<Response, "headers" | "ok" | "redirected">): boolean => {
    const host = hostname.toLowerCase().replace(/\.$/, "");
    const loopback =
        host === "localhost" ||
        host.endsWith(".localhost") ||
        host === "home.pside.test" ||
        host === "[::1]" ||
        host === "::1" ||
        (/^127(?:\.\d{1,3}){3}$/.test(host) && host.split(".").every((part) => Number(part) <= 255));
    if (!loopback || !reply.ok || reply.redirected || reply.headers.has("Psibase-Light")) return false;
    const number = reply.headers.get("Psibase-Block") ?? "";
    const id = reply.headers.get("Psibase-Block-Id") ?? "";
    return /^\d{1,10}$/.test(number) && /^[0-9a-f]{64}$/i.test(id) && parseInt(id.slice(0, 8), 16) === Number(number);
};
