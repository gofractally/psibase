// The page's own words for a time and a size.

const sameDay = (a: Date, b: Date) => a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();

export const clock = (ms: number): string => new Date(ms).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });

/** A line's date in the list: the time today, then "3 Dec", then "3 Dec 2025" for another year. */
export const listTime = (ms: number, now = Date.now()): string => {
    if (!ms) return "";
    const d = new Date(ms);
    const today = new Date(now);
    if (sameDay(d, today)) return clock(ms);
    if (d.getFullYear() === today.getFullYear()) return d.toLocaleDateString("en-GB", { day: "numeric", month: "short" });
    return d.toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" });
};

/** "Sat 12 Dec 2026, 14:05" */
export const fullTime = (ms: number): string => `${new Date(ms).toLocaleDateString("en-GB", { weekday: "short", day: "numeric", month: "short", year: "numeric" })}, ${clock(ms)}`;

/** "812 B", "14 KB", "1.2 MB" (1 KB = 1024 bytes). */
export const sizeOf = (bytes: number): string => {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
};

/** "1 hour", "2 days", "30 days", "1 year" */
export const span = (seconds: number): string => {
    const say = (n: number, unit: string) => `${n} ${unit}${n === 1 ? "" : "s"}`;
    if (seconds % (365 * 86400) === 0) return say(seconds / (365 * 86400), "year");
    if (seconds >= 86400) return say(Math.round(seconds / 86400), "day");
    if (seconds >= 3600) return say(Math.round(seconds / 3600), "hour");
    return say(Math.max(1, Math.round(seconds / 60)), "minute");
};

/** A hue of its own for a name: the same everywhere it is drawn. */
export const hueOf = (text: string): number => {
    let h = 7;
    for (const c of text) h = (h * 31 + (c.codePointAt(0) ?? 0)) % 360;
    return h;
};
