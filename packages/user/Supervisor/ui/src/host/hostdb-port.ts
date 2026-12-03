// A `RowStore` REACHED OVER A PORT (PLAN-HOSTDB-HOST-SIDE A.2, `remote.ts`;
// stage 0d). When the host's records are rows of the node's `hostdb`, the
// FRAME is who asks the node (the device cookie is sent from a document of
// the supervisor's origin, and the frame is where the client key is
// reached); a host that lives in a SharedWorker asks a frame. These are the
// two message pairs for that, shaped like `submit` / `submitted` of
// remote.ts, and the two ends.
//
// NOT USED ON THIS LINE: nothing sends these messages on bytemaster/head
// (remote.ts is unchanged); tests run the two ends over a port in memory.
//
// What crosses: stored names (HMACs), SEALED bytes and their hashes, and the
// store's answer. No key, no cookie, no token and no plaintext row: sealing
// and opening stay on the side that asks with a `Sealer`, which is for the
// stage that wires this in to place (the frame, by this design).
import type { BatchOp, BatchResult, RowStore, RowsRead } from "./hostdb-rows";
import type { Port } from "./remote";

/** From whoever wants rows, to whoever has the store. `n`: the asker's number for the answer. */
export type RowsAsk = { t: "rows-read"; n: number; keys: string[] } | { t: "rows-batch"; n: number; ops: BatchOp[] };
export type RowsAnswer = { t: "rows-read-done"; n: number; read: RowsRead } | { t: "rows-batch-done"; n: number; result: BatchResult };

/** The end that has the store (a frame): answers every ask, a throw of the store's included. */
export const serveRows = (port: Port<RowsAsk, RowsAnswer>, rows: RowStore) =>
    port.onMessage((ask) => {
        if (ask.t === "rows-read")
            void rows
                .read(ask.keys)
                .catch((e): RowsRead => ({ ok: false, why: `the store failed: ${(e as Error)?.message ?? e}` }))
                .then((read) => port.post({ t: "rows-read-done", n: ask.n, read }));
        else if (ask.t === "rows-batch")
            void rows
                .batch(ask.ops)
                .catch((e): BatchResult => ({ ok: false, conflict: false, why: `the store failed: ${(e as Error)?.message ?? e}` }))
                .then((result) => port.post({ t: "rows-batch-done", n: ask.n, result }));
    });

/**
 * The end that asks (a host in a worker): the store behind `port`. `gone`
 * is called when the port's other end is gone (the frame's lock was
 * granted): everything still asked is answered as NOT answered (a read: no
 * answer; a write: not stored, and not a conflict, so it is not tried
 * again as if another host had written), and so is everything asked after.
 */
export const remoteRows = (port: Port<RowsAnswer, RowsAsk>): RowStore & { gone(): void } => {
    let next = 1;
    let gone = false;
    const reads = new Map<number, (read: RowsRead) => void>();
    const batches = new Map<number, (result: BatchResult) => void>();
    const noRead: RowsRead = { ok: false, why: "the frame that reads the device's records is gone" };
    const noBatch: BatchResult = { ok: false, conflict: false, why: "the frame that writes the device's records is gone" };
    port.onMessage((answer) => {
        if (answer.t === "rows-read-done") {
            reads.get(answer.n)?.(answer.read);
            reads.delete(answer.n);
        } else if (answer.t === "rows-batch-done") {
            batches.get(answer.n)?.(answer.result);
            batches.delete(answer.n);
        }
    });
    return {
        kind: "node",
        read: (keys) =>
            new Promise((resolve) => {
                if (gone) return resolve(noRead);
                const n = next++;
                reads.set(n, resolve);
                port.post({ t: "rows-read", n, keys });
            }),
        batch: (ops) =>
            new Promise((resolve) => {
                if (gone) return resolve(noBatch);
                const n = next++;
                batches.set(n, resolve);
                port.post({ t: "rows-batch", n, ops });
            }),
        gone: () => {
            gone = true;
            for (const resolve of reads.values()) resolve(noRead);
            for (const resolve of batches.values()) resolve(noBatch);
            reads.clear();
            batches.clear();
        },
    };
};
