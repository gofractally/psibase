/** When a session's token runs out, in seconds from now; nothing if it does not say. */
export const lifeOf = (token: string): number | undefined => {
    try {
        const body = token.split(".")[1].replace(/-/g, "+").replace(/_/g, "/");
        const exp: unknown = (JSON.parse(atob(body)) as { exp?: unknown }).exp;
        return typeof exp === "number" ? Math.max(0, Math.floor(exp - Date.now() / 1000)) : undefined;
    } catch {
        return undefined;
    }
};
