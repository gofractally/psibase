// The page's own words for a time, a day and a size.
//
// A TIME IS ITS SENDER'S WORD, and not every number of milliseconds is a moment a date can be made of (JavaScript's
// dates end 8.64e15 ms either side of 1970; the plugin's u64 goes much further). Such a time is NO time: each function
// here answers "" for it, never the words a date that is none is spelled with, and whoever draws it draws nothing.
// The same for a size that is none (negative, or no number).

/** Whether a date can be made of it. */
export const isMoment = (ms: number): boolean => !Number.isNaN(new Date(ms).getTime());

const sameDay = (a: Date, b: Date) => a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();

/** Which day a moment is in, as a key: two messages of one local day have the same. "": no moment, so no day. */
export const dayKey = (ms: number): string => {
    if (!isMoment(ms)) return "";
    const d = new Date(ms);
    return `${d.getFullYear()}-${d.getMonth() + 1}-${d.getDate()}`;
};

/** "Today", "Yesterday", "Wednesday", then "3 December 2026". */
export const dayName = (ms: number, now = Date.now()): string => {
    if (!isMoment(ms)) return "";
    const d = new Date(ms);
    const today = new Date(now);
    if (sameDay(d, today)) return "Today";
    if (sameDay(d, new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1))) return "Yesterday";
    if (now > ms && now - ms < 6 * 86_400_000) return d.toLocaleDateString("en-GB", { weekday: "long" });
    return d.toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" });
};

/** "3 December 2026"; "": no moment. */
export const dateName = (ms: number): string => (isMoment(ms) ? new Date(ms).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" }) : "");

/** "14:05"; "": no moment. */
export const clock = (ms: number): string => (isMoment(ms) ? new Date(ms).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" }) : "");

/** A conversation's last line in the list: the time today, "Yesterday", the weekday, then the date. */
export const listTime = (ms: number, now = Date.now()): string => {
    if (!ms || !isMoment(ms)) return "";
    const d = new Date(ms);
    const today = new Date(now);
    if (sameDay(d, today)) return clock(ms);
    if (sameDay(d, new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1))) return "Yesterday";
    if (now > ms && now - ms < 6 * 86_400_000) return d.toLocaleDateString("en-GB", { weekday: "short" });
    return d.toLocaleDateString("en-GB", { day: "numeric", month: "short" });
};

/** "812 B", "14 KB", "1.2 MB" (1 KB = 1024 bytes); "": what is no size. */
export const sizeOf = (bytes: number): string => {
    if (!Number.isFinite(bytes) || bytes < 0) return "";
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
};
