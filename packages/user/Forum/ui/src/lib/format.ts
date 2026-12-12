// How times and numbers are written, and the picture of an account that has none.

/** "5m", "3h", "12d", then a date. */
export const ago = (seconds: number, now = Date.now() / 1000): string => {
    if (!seconds) return "";
    const s = Math.max(0, now - seconds);
    if (s < 3600) return `${Math.max(1, Math.round(s / 60))}m`;
    if (s < 86400) return `${Math.round(s / 3600)}h`;
    if (s < 30 * 86400) return `${Math.round(s / 86400)}d`;
    return new Date(seconds * 1000).toLocaleDateString("en-US", { month: "short", day: "numeric" });
};

export const day = (seconds: number): string =>
    seconds
        ? new Date(seconds * 1000).toLocaleDateString("en-US", { month: "short", day: "numeric", year: "numeric" })
        : "";

export const count = (n: number): string => n.toLocaleString("en-US");

const hash = (text: string) => {
    let h = 2166136261;
    for (const c of text) {
        h ^= c.charCodeAt(0);
        h = Math.imul(h, 16777619);
    }
    return h >>> 0;
};

/** The identicon of an account: a hue and the cells of a 5 by 5 pattern, mirrored. */
export const identicon = (account: string): { hue: number; cells: [number, number][] } => {
    const h = hash(account);
    const cells: [number, number][] = [];
    for (let y = 0; y < 5; y++)
        for (let x = 0; x < 3; x++)
            if ((h >> (y * 3 + x)) & 1) {
                cells.push([x + 1, y + 1]);
                if (x < 2) cells.push([5 - x, y + 1]);
            }
    return { hue: h % 360, cells };
};

export const ROLE_NAME: Record<number, string> = { 0: "member", 1: "moderator", 2: "admin", 255: "left" };
