type ReadWindow = {
    lower: Uint8Array;
    upper: Uint8Array;
    point: boolean;
    limit: number;
    accept(key: Uint8Array, value: Uint8Array): void;
    single(): void;
};

const MIN_WINDOWS = 4;
const MAX_ROWS = 1024;

// IndexedDB orders binary keys after strings and before arrays. A binary lower bound
// excludes unrelated string keys, even when the first key is zero bytes long.
export const firstKey = new ArrayBuffer(0);
export const rowKey = (key: IDBValidKey) => new Uint8Array((key as IDBValidKey[])[4] as ArrayBuffer);

export const tableReads = (
    store: IDBObjectStore,
    chain: string,
    user: string,
    app: string,
    compare: (a: Uint8Array, b: Uint8Array) => number,
) => {
    const first = new Map<string, IDBRequest<IDBValidKey | undefined>>();
    const last = new Map<string, IDBRequest<IDBCursor | null>>();
    const windows = new Map<string, ReadWindow[]>();
    const key = (table: string, bytes: ArrayBuffer | []) => [chain, user, app, table, bytes];
    const bounds = (table: string) => IDBKeyRange.bound(key(table, firstKey), key(table, []));
    const boundary = (table: string, forward: boolean, cursor: Uint8Array) => {
        if (forward) {
            const request = first.get(table) ?? store.getKey(bounds(table));
            first.set(table, request);
            return () => request.result !== undefined && compare(rowKey(request.result), cursor) <= 0;
        }
        const request = last.get(table) ?? store.openKeyCursor(bounds(table), "prev");
        last.set(table, request);
        return () => !!request.result && compare(rowKey(request.result.key), cursor) >= 0;
    };

    const before = (key: Uint8Array, bound: Uint8Array, inclusive: boolean) => {
        const order = compare(key, bound);
        return order < 0 || (inclusive && order === 0);
    };
    const scan = (table: string, group: ReadWindow[], expected: number) => {
        const singles = () => group.forEach((w) => w.single());
        if (group.length < MIN_WINDOWS) return singles();
        const start = group[0];
        const end = group[group.length - 1];
        const span = IDBKeyRange.bound(
            key(table, start.lower.buffer as ArrayBuffer),
            key(table, end.upper.buffer as ArrayBuffer),
            !start.point,
            !end.point,
        );
        const limit = expected + group.length + 1;
        const request = store.getAllKeys(span, limit);
        request.onsuccess = () => {
            const keys = request.result;
            if (keys.length === limit) return singles();
            // Keys and values must come from one snapshot. Split at every
            // unrequested key so gaps never pull unrelated values into memory.
            const bytes = keys.map(rowKey);
            const runs: { offset: number; targets: ReadWindow[] }[] = [];
            let i = 0;
            for (const w of group) {
                while (i < keys.length && before(bytes[i], w.lower, !w.point)) ++i;
                let run = runs[runs.length - 1];
                const stop = Math.min(keys.length, i + w.limit);
                while (i < stop && before(bytes[i], w.upper, w.point)) {
                    if (!run || run.offset + run.targets.length !== i) {
                        run = { offset: i, targets: [] };
                        runs.push(run);
                    }
                    run.targets.push(w);
                    ++i;
                }
            }
            for (const { offset, targets } of runs) {
                const range = IDBKeyRange.bound(keys[offset], keys[offset + targets.length - 1]);
                const values = store.getAll(range, targets.length);
                values.onsuccess = () => {
                    const rows = values.result;
                    if (rows.length !== targets.length) throw new Error("inconsistent table read");
                    targets.forEach((w, j) => w.accept(bytes[offset + j], rows[j]));
                };
            }
        };
    };

    const flush = () => {
        for (const [table, requests] of windows) {
            requests.sort((a, b) => compare(a.lower, b.lower));
            let group: ReadWindow[] = [];
            let expected = 0;
            for (const w of requests) {
                const previous = group[group.length - 1];
                if (previous && (expected + w.limit > MAX_ROWS || compare(previous.upper, w.lower) >= 0)) {
                    scan(table, group, expected);
                    group = [];
                    expected = 0;
                }
                group.push(w);
                expected += w.limit;
            }
            scan(table, group, expected);
        }
    };
    const add = (table: string, window: ReadWindow) => {
        let group = windows.get(table);
        if (!group) windows.set(table, (group = []));
        group.push(window);
    };
    return { add, boundary, flush };
};

export type TableReads = ReturnType<typeof tableReads>;
