// The page's own words for a time, a day and a size.

const sameDay = (a: Date, b: Date) => a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();

/** Which day a moment is in, as a key: two messages of one local day have the same. */
export const dayKey = (ms: number): string => {
    const d = new Date(ms);
    return `${d.getFullYear()}-${d.getMonth() + 1}-${d.getDate()}`;
};

/** "Today", "Yesterday", "Wednesday", then "3 December 2026". */
export const dayName = (ms: number, now = Date.now()): string => {
    const d = new Date(ms);
    const today = new Date(now);
    if (sameDay(d, today)) return "Today";
    if (sameDay(d, new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1))) return "Yesterday";
    if (now > ms && now - ms < 6 * 86_400_000) return d.toLocaleDateString("en-GB", { weekday: "long" });
    return d.toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" });
};

/** "14:05" */
export const clock = (ms: number): string => new Date(ms).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });

/** A conversation's last line in the list: the time today, "Yesterday", the weekday, then the date. */
export const listTime = (ms: number, now = Date.now()): string => {
    if (!ms) return "";
    const d = new Date(ms);
    const today = new Date(now);
    if (sameDay(d, today)) return clock(ms);
    if (sameDay(d, new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1))) return "Yesterday";
    if (now > ms && now - ms < 6 * 86_400_000) return d.toLocaleDateString("en-GB", { weekday: "short" });
    return d.toLocaleDateString("en-GB", { day: "numeric", month: "short" });
};

/** "812 B", "14 KB", "1.2 MB" (1 KB = 1024 bytes). */
export const sizeOf = (bytes: number): string => {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
};

/** How long a call was: "45 s", "3 min 12 s", "1 h 4 min". */
export const lasted = (secs: number): string => {
    const s = Math.max(0, Math.floor(secs));
    if (s < 60) return `${s} s`;
    if (s < 3600) return `${Math.floor(s / 60)} min ${s % 60} s`;
    return `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} min`;
};

/** A call's running time: "0:07", "12:40", "1:02:09". */
export const timer = (secs: number): string => {
    const s = Math.max(0, Math.floor(secs));
    const two = (n: number) => String(n).padStart(2, "0");
    return s < 3600 ? `${Math.floor(s / 60)}:${two(s % 60)}` : `${Math.floor(s / 3600)}:${two(Math.floor((s % 3600) / 60))}:${two(s % 60)}`;
};
