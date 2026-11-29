/**
 * Which history row the person last looked at, per account, kept on this
 * device. Rows newer than it are "new". An empty string means "nothing had
 * happened yet", so every row since then counts as new.
 */
const KEY = (user: string) => `favor.notifications.seen.${user}`;

export function readSeen(user: string): string | null {
    try {
        return localStorage.getItem(KEY(user));
    } catch {
        return null;
    }
}

export function writeSeen(user: string, key: string) {
    try {
        localStorage.setItem(KEY(user), key);
    } catch {
        // private mode / quota
    }
}

/**
 * The rows in `keys` (newest first) that come before `seen`. A `seen` that
 * is not in the list has scrolled out of it, so every row is new.
 */
export function rowsSince<T>(
    rows: T[],
    keyOf: (row: T) => string,
    seen: string,
): T[] {
    const at = rows.findIndex((row) => keyOf(row) === seen);
    return at === -1 ? rows : rows.slice(0, at);
}
