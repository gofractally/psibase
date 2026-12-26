// A STAND-IN FOR THE BROWSER'S DATABASE, for the tests of what the vault keeps (store.ts over `indexedDB`): rows by
// their id, in memory, answered when the transaction is done as the browser answers. A test puts it in the
// browser's place: `vi.stubGlobal("indexedDB", fakeDatabase())`.
export const fakeDatabase = () => {
    const rows = new Map<string, unknown>();
    const request = <T>(tx: { oncomplete?: () => void }, result: T) => {
        const req = { result };
        queueMicrotask(() => tx.oncomplete?.());
        return req;
    };
    const db = {
        createObjectStore: () => undefined,
        close: () => undefined,
        transaction: () => {
            const tx: { oncomplete?: () => void; objectStore: () => unknown } = {
                objectStore: () => ({
                    get: (id: string) => request(tx, rows.get(id)),
                    put: (row: { id: string }) => (rows.set(row.id, row), request(tx, row.id)),
                    delete: (id: string) => (rows.delete(id), request(tx, undefined)),
                    getAllKeys: () => request(tx, [...rows.keys()]),
                }),
            };
            return tx;
        },
    };
    return {
        open: () => {
            const req: { result: typeof db; onsuccess?: () => void } = { result: db };
            queueMicrotask(() => req.onsuccess?.());
            return req;
        },
    };
};
