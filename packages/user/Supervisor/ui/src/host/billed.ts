// A BLOCK'S BILLS ON THEIR WAY FROM THE HOST TO ITS FRAMES: what is said, and the two ends.
//
// The network's billing service tells the payer of every transaction what it was billed. The HOST hears that, where
// it hears every event (./events.ts hands a block's events to ./billed-tap.ts, which reads the bills among them).
// The log of what this browser sent is kept by the FRAMES (./signed-log.ts), and a frame is another context than its
// host wherever the host is a worker. So:
//   - what the host heard is SAID here (`sayBilled`), to whoever serves that host's frames (./remote.ts
//     `serveHost`, which listens with `onBilled` and posts it to its frames, as `billed`);
//   - what a frame is posted is HANDED here (`handBilled`) to the log's ear in that frame (`setBilledEar`: set by
//     ./signed-log.ts when it is loaded, which is before a frame's first push; a frame that never loaded it sent
//     nothing, has no ear, and drops what it is handed).
// A host in the frame itself (no SharedWorker) goes the same way, with both ends in one context.
//
// THIS FILE IMPORTS NOTHING and holds no bill. It is loaded by every frame and by the worker, whose script is one
// file: it must not reach ./signed-log.ts (which loads the rows' code when it folds) or the socket's codec.

/**
 * What one transaction was billed, as the log keeps it: the time it ran (ns), its size (bytes), the billed bytes its
 * writes added to the chain's state and those they removed, and what it cost in all, in the billing token's smallest
 * unit (negative where giving disk back paid more than was charged). Each as DIGITS: they are 64-bit numbers.
 */
export type Bill = { cpuNs: string; netBytes: string; diskAdded: string; diskRemoved: string; cost: string };
/**
 * An account's bills in one block: how many, and where it is ONE, that bill. (Of several only their number is said:
 * a bill names no transaction, so several cannot be told apart, and what cannot be used is not carried.)
 */
export type BilledGroup = { account: string; block: number; count: number; bill?: Bill };

const listeners = new Set<(group: BilledGroup) => void>();
/** THE HOST'S END. `listener` hears every group said in this context from now on (said twice, it listens once), until `offBilled`. */
export const onBilled = (listener: (group: BilledGroup) => void): void => void listeners.add(listener);
export const offBilled = (listener: (group: BilledGroup) => void): void => void listeners.delete(listener);
/** For a test: how many listen in this context. */
export const billedListeners = (): number => listeners.size;
/** Says `group` to everybody listening in this context. NEVER THROWS: it is called while a block's events are delivered, and a listener's fault is not theirs. */
export const sayBilled = (group: BilledGroup): void => {
    for (const listener of [...listeners]) {
        try {
            listener(group);
        } catch (e) {
            console.error("a block's bills could not be passed on", e);
        }
    }
};

let ear: ((said: unknown) => void) | undefined;
/** THE FRAME'S END. Whoever keeps bills in this context (./signed-log.ts `heardBilled`); none: nobody does. */
export const setBilledEar = (to: ((said: unknown) => void) | undefined): void => void (ear = to);
/** What a frame was posted of a block's bills, as it came, to this context's ear. NEVER THROWS: it is called where a frame takes its host's messages. */
export const handBilled = (said: unknown): void => {
    try {
        ear?.(said);
    } catch (e) {
        console.error("a block's bills could not be taken", e);
    }
};
