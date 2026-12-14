// A PAGE'S READS ARE NOT OLDER THAN WHAT THE PAGE WAS TOLD.
//
// The node sends a transaction's events when it is applied, and answers a query from its head, which holds that
// transaction only when the block is done: for about a second after an event a plain read is of the block BEFORE,
// and a page that read again because of the event drew the old state and heard nothing more.
//
// So a page has a FLOOR: the highest block of an event its app's plugin told it (client-plugin.ts raises it before
// the handler runs; the handler is given the block too). Every query the page then makes says it to the node
// (`Psibase-At-Least-Block`), and an answer that is still a little below is asked for again, a bounded number of
// times, by the one rule the host keeps (floor.ts). THE PAGE WRITES NO LOOP AND NO TIMER:
//   - a query through its client plugin (`clientPlugin().call`): the host holds the same floor for the page;
//   - `fetch` of a service's `/graphql` or `/pql` (plain, or through rpc.ts): rpc.ts wraps the page's fetch;
//   - a call into a plugin of the older kind (`getSupervisor().functionCall`): the request says the floor.
// A page that knows a block by other means (its own write) raises the floor itself: `raiseReadFloor(block)`.
import { ASK_AGAIN, AT_LEAST_BLOCK, BLOCK_STAMP, WAITED, askAgain, blockNumber, judge } from "./floor";

let floor = 0;

/** The page was told something of `block`: nothing it reads from now on is asked for below it. (What is no block number changes nothing.) */
export const raiseReadFloor = (block: unknown): void => {
    const n = blockNumber(block);
    if (n > floor) floor = n;
};
/** The page's floor (0: none). */
export const readFloor = (): number => floor;
/** The request headers that say the block a read must be of or after: the page's floor, or `block` where that is higher. None where there is none. */
export const atLeast = (block?: number): Record<string, string> => {
    const n = Math.max(floor, blockNumber(block));
    return n ? { [AT_LEAST_BLOCK]: String(n) } : {};
};

/** Whether a request is a service's query (a POST to its `/graphql` or `/pql`) whose body can be sent again. */
export const isQuery = (url: string, init: RequestInit = {}): boolean => {
    if ((init.method ?? "GET").toUpperCase() !== "POST") return false;
    const body = init.body;
    if (!(body == null || typeof body === "string" || body instanceof ArrayBuffer || ArrayBuffer.isView(body))) return false;
    try {
        const path = new URL(url, "https://x.invalid/").pathname;
        return path.endsWith("/graphql") || path.endsWith("/pql");
    } catch {
        return false;
    }
};

const sleep = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

/**
 * ONE QUERY, AT THE PAGE'S FLOOR OR AFTER. `ask(init)` makes the request. With no floor it is made once, as it was
 * given. With one, the header says it (a number the caller put there itself counts if it is higher); an answer
 * stamped a little below is asked for again (floor.ts: at most `ASK_AGAIN.times` more, or once where the node
 * itself waited), then used as it is, and the floor comes down to it so that the next read does not wait again;
 * one far below means the chain the page knew is gone: the floor is dropped and the answer used. An answer that
 * says no block is used.
 */
export const fetchAtLeast = async (ask: (init: RequestInit) => Promise<Response>, init: RequestInit = {}, pause: (ms: number) => Promise<void> = sleep): Promise<Response> => {
    const headers = new Headers(init.headers);
    const want = Math.max(floor, blockNumber(Number(headers.get(AT_LEAST_BLOCK) ?? 0)));
    if (!want) return ask(init);
    headers.set(AT_LEAST_BLOCK, String(want));
    const asked = { ...init, headers };
    let answer = await ask(asked);
    for (let again = 0; ; ++again) {
        const stamp = blockNumber(Number(answer.headers.get(BLOCK_STAMP) ?? 0));
        const verdict = judge(want, stamp);
        if (verdict === "use") return answer;
        if (verdict === "far") {
            floor = 0;
            return answer;
        }
        const wait = askAgain(again, answer.headers.has(WAITED));
        if (wait === undefined) {
            if (floor > stamp) floor = stamp;
            return answer;
        }
        if (wait > 0) await pause(wait);
        answer = await ask(asked);
    }
};
/** (For a test: a page of its own has no floor.) */
export const _resetReadFloor = (): void => void (floor = 0);
export { ASK_AGAIN };
