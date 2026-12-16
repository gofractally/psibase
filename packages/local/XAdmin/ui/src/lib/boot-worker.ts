// THE BOOT'S TRANSACTIONS ARE BUILT HERE, OFF THE PAGE'S OWN THREAD (gofractally/psibase#2552).
//
// Building them is ONE call of the page's wasm (wasm/src/lib.rs, `boot_transactions`): it reads every package,
// orders them, compresses their files and packs the first block and every transaction after it, and it returns
// only when all of that is done. On the page's own thread nothing could be drawn for as long as it ran: no step, no
// second ticking, no moving bar. It cannot be split from here (the work is inside one function of the boot library,
// rust/psibase/src/boot.rs, which builds all the transactions of a boot together: the first block names the hash
// of each), and a call into wasm cannot give the thread back part-way, so it is run in a worker.
//
// HOW FAR IT IS, IT SAYS ITSELF: the wasm calls `prepared(done, of)` as it goes over the packages
// (src/lib/boot-prepared.ts), from inside that one call, and each is passed to the page as it comes: a message from
// a worker is delivered while the worker is still at work.
//
// What comes in and goes out is what `bootTransactions` takes and gives, unchanged: nothing else is done here.
import { boot } from "wasm-transpiled";

import { listenPrepared } from "./boot-prepared";

export interface BuildRequest {
    producer: string;
    packages: Uint8Array[];
    blockSigningKeyPem: string | undefined;
    accountKeyPem: string | undefined;
    compression: number;
    opening: Parameters<typeof boot.bootTransactions>[5];
}

/**
 * `ready`: said once, when this worker can take the request. (The wasm is loaded as the worker starts, and a
 * request sent before that is done would find nobody listening: the page sends it when it is told.)
 */
export type BuildReply =
    | { ready: true }
    /** So many of the packages are prepared (any number of these before the last reply). */
    | { prepared: number; of: number }
    | { ok: true; boot: Uint8Array; transactions: { bytes: Uint8Array; completed: number; started: number }[]; labels: string[] }
    | { ok: false; words: string };

type Built = Extract<BuildReply, { ok: boolean }>;
const scope = self as unknown as { onmessage: ((event: MessageEvent<BuildRequest>) => void) | null; postMessage: (reply: BuildReply, transfer?: Transferable[]) => void };

listenPrepared((done, of) => scope.postMessage({ prepared: done, of }));

scope.onmessage = (event) => {
    const { producer, packages, blockSigningKeyPem, accountKeyPem, compression, opening } = event.data;
    try {
        const [first, transactions, labels] = boot.bootTransactions(producer, packages, blockSigningKeyPem, accountKeyPem, compression, opening);
        const reply: Built = { ok: true, boot: first, transactions: transactions.map(([bytes, completed, started]) => ({ bytes, completed, started })), labels };
        // (Handed over, not copied: megabytes.)
        scope.postMessage(reply, [first.buffer as ArrayBuffer, ...transactions.map(([bytes]) => bytes.buffer as ArrayBuffer)]);
    } catch (e) {
        scope.postMessage({ ok: false, words: e instanceof Error ? e.message : String(e) });
    }
};
scope.postMessage({ ready: true });
