// A group identifies one conversation only inside one app and one signed-in
// Home session. Keep the original bytes out of OS identifiers. Group object
// identity is stable across updates and changes when a cleared group reopens.
export type MentionSummary = {
    app: string;
    group: Uint8Array;
    count: number;
    quiet: boolean;
    authors: readonly string[];
};
type Entry = { app: string; group: Uint8Array; senders: { author: string; known: boolean }[]; shown: boolean; timer?: ReturnType<typeof setTimeout> };

export function mentionKey(value: unknown): value is Uint8Array {
    return value instanceof Uint8Array && value.length === 16 && value.buffer instanceof ArrayBuffer;
}
function same(a: Uint8Array, b: Uint8Array) {
    return a.every((byte, i) => b[i] === byte);
}

// Only Home-authorized events enter this queue. A fixed window, rather than
// a sliding timeout, lets a busy conversation keep updating during a burst.
export function mentionGroups(changed: (item: MentionSummary) => void, delayMs = 250) {
    const live = new Set<Entry>();
    function find(app: string, group: Uint8Array) {
        return Array.from(live).find(x => x.app === app && same(x.group, group));
    }
    function emit(entry: Entry) {
        clearTimeout(entry.timer);
        entry.timer = undefined;
        const quiet = entry.shown;
        entry.shown = entry.senders.length > 0;
        if (!entry.shown) live.delete(entry);
        if (quiet || entry.shown)
            changed({ app: entry.app, group: entry.group, count: entry.senders.length, quiet, authors: [...new Set(entry.senders.map(x => x.author))] });
    }
    function remove(entry: Entry) {
        entry.senders.length = 0;
        emit(entry);
    }
    function clear(app: string, group: Uint8Array, account?: string) {
        if (!mentionKey(group)) return;
        const entry = find(app, group);
        if (!entry) return;
        if (account === undefined) return remove(entry);
        const before = entry.senders.length;
        entry.senders = entry.senders.filter(a => a.author !== account);
        if (before === entry.senders.length) return;
        if (entry.shown || !entry.senders.length) emit(entry);
    }
    return {
        add(app: string, group: Uint8Array, author: string, known = false) {
            if (!mentionKey(group)) return;
            let entry = find(app, group);
            if (!entry) {
                if (live.size >= 128 || Array.from(live).filter(x => x.app === app).length >= 32) return;
                entry = { app, group: group.slice(), senders: [], shown: false };
                live.add(entry);
            }
            if (entry.senders.length === 256) entry.senders.shift();
            entry.senders.push({ author, known });
            const target = entry;
            entry.timer ??= setTimeout(() => emit(target), delayMs);
        },
        clear,
        drop(app?: string) {
            for (const entry of live) if (app === undefined || app === entry.app) remove(entry);
        },
        // Re-evaluate earlier senders when contacts or privacy decisions change.
        filter(allowed: (app: string, author: string, known: boolean) => boolean) {
            for (const entry of live) {
                const before = entry.senders.length;
                entry.senders = entry.senders.filter(a => allowed(entry.app, a.author, a.known));
                if (before !== entry.senders.length && (entry.shown || !entry.senders.length)) emit(entry);
            }
        },
        flush() {
            for (const entry of live) if (entry.timer !== undefined) emit(entry);
        },
    };
}
