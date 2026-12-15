// WHERE THE CHAIN'S BOOT STANDS, AS THE NODE SAYS IT (x-admin's GET /boot:
// packages/local/XAdmin/src/XAdmin.cpp, `bootState`). The page that boots a
// chain holds the boot's transactions in memory only; whatever it shows
// after a reload, or after an answer was lost, it takes from here.
//
// Nothing here reads `window` (test/boot-state.test.mjs).
import { type BootState } from "./boot-run.ts";

/** The node's answer, or nothing if it is not one. */
export const parseBootState = (body: unknown): BootState | undefined => {
    const b = typeof body === "object" && body !== null && !Array.isArray(body) ? (body as Record<string, unknown>) : undefined;
    if (!b || typeof b.chain !== "boolean" || typeof b.finished !== "boolean" || typeof b.left !== "number" || !Number.isInteger(b.left) || b.left < 0) return undefined;
    return { chain: b.chain, finished: b.finished, left: b.left };
};

export type BootStanding =
    /** No chain: the node is to make or join one. */
    | { is: "none" }
    /** A chain whose boot ran to its end. */
    | { is: "finished" }
    /** A chain part-way through its boot: `left` of its transactions have not run. */
    | { is: "unfinished"; left: number };

export const bootStanding = (state: BootState): BootStanding =>
    !state.chain ? { is: "none" } : state.finished ? { is: "finished" } : { is: "unfinished", left: state.left };

/**
 * What a page that makes or joins a chain shows as it is LOADED: those pages
 * are for a node with no chain. A node that has one is shown the admin pages,
 * whatever the tab held before it was loaded again. No answer: the setup
 * pages, which refuse on their own what the node refuses.
 *
 * `started`: this tab started a boot and its person has not been shown the
 * boot's end (src/lib/boot-mark.ts). If the node says that boot ran to its
 * end, the person is TOLD: the boot's end screen, not the dashboard with
 * nothing said. (A boot left part-way is said on the admin pages.)
 */
export const setupOnLoad = (state: BootState | undefined, started = false): "setup" | "admin" | "told" =>
    !state?.chain ? "setup" : state.finished && started ? "told" : "admin";

/**
 * What the admin pages say of a chain whose boot is unfinished, to somebody
 * who did not start it in this tab (or loaded the tab again). The boot's
 * transactions exist only in the tab that started it.
 */
export const unfinishedWords = (left: number): string =>
    `This chain's boot is not finished: ${left} of its transactions ${left === 1 ? "has" : "have"} not run, and until they have the chain takes nothing else. ` +
    "If the tab that started the boot is still open, it is sending them: leave it open and do not reload it. " +
    "If that tab was closed or loaded again, they are gone: they existed only there, and they cannot be made again. The chain then has to be started over.";

/** `promise`, or after `ms` a failure that says what was waited for. */
export const within = <T>(ms: number, what: string, promise: Promise<T>, timer: (ms: number) => Promise<void> = (t) => new Promise((r) => setTimeout(r, t))): Promise<T> =>
    Promise.race([
        promise,
        timer(ms).then(() => {
            throw new Error(`The node did not answer in ${Math.round(ms / 1000)} s: ${what}.`);
        }),
    ]);
