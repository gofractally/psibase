// WHAT EACH WINDOW OF A WALK ASKED FOR AND WAS NOT ANSWERED: the record signin-lib.mjs keeps of every request of every
// window, and prints where a step fails AND at a walk's end, so that what one take left unanswered can be held beside
// another's.
//
// THIS MODULE LOADS NOTHING AND REACHES NOTHING: no browser, no file, no address. signin-lib.mjs feeds it what the
// browser says (WHO SAYS WHAT, below), and request-record.selftest.mjs plays it requests and a clock.
//
// WHAT THE LINE OF AN UNANSWERED REQUEST SAYS:
//   "no status"                            the status line never came. With it: whether the browser said that it SENT
//                                          the request (one can wait in the browser for a connection: to a node that
//                                          speaks HTTP/1.1 a browser keeps six for a host).
//   "status N after M ms, body not ended"  the status line came, and the body's end did not. With it: the protocol, the
//                                          connection (the browser's number for it, and whether it had been used
//                                          before), when the browser began the request, sent it and had the headers,
//                                          and how many bytes of the body came, against the Content-Length given.
//   AND WHETHER THE FRAME THAT ASKED IS STILL ATTACHED, and at the address it asked from: a request whose asker is
//   gone has nobody left to end it.
// A request that FAILED is not unanswered: it is counted under the browser's own word for the failure, and the last
// few of a window are listed.
//
// A WORKER'S OWN SCRIPT IS NOT UNANSWERED EITHER. The walk is told of the request for the script a worker is started
// from and of its status line, and never of its end: in the take wn-1 (manage-keys.mjs to its first step, green) the
// vault's worker had run, and its script stood at the walk's end as "status 200 after 4 ms, body not ended", which
// reads as a stall and was none. So a request of kind script that has its status line, for the address the tab named
// as that of a worker it started (`worker`), is said as "status N after M ms; a worker's own script: its end is not
// told to the walk", is counted apart in its window's line, and is not among the unanswered. One that has NO status
// is unanswered like any other. (Seen, not explained: why no end is told was not read in the browser library.)
//
// THE WALK'S OWN REQUEST. A request that has had NO STATUS for STUCK_MS is one of two things: the node does not
// answer, or the connection the browser put the request on is stuck. To tell them apart the walk then asks the same
// host for OWN_PATH itself, ON A NEW CONNECTION (`ask`, which signin-lib.mjs gives: not the page's), and what came of
// that stands under the request's line. ONCE for a request, OWN_ASKS_A_TAKE times in a take, and never again
// whatever it gave. The request's own timer starts it, and nothing waits for it: no step is a moment longer.
//
// THE FRAME'S OWN FETCH. The walk's own request goes from the walk's process, on a connection of its own: it says
// whether the node answers, and nothing of the way the page itself has to the host. So a step that ends with a request
// of kind script unanswered can have THE FRAME THAT ASKED FOR IT fetch the same address itself (`askedAgain`, with
// what signin-lib.mjs gives it to ask with). Answered there while the script's own request still stands: it is that
// one request that is held, and the frame's way to the host is open. With it: how many workers the browser library
// lists for the frame's page, and how many of them at that script's address. Of AGAIN_AT_MOST requests at most, the
// oldest first, and how many more there are is said; what is thrown on the way is said in the request's line and goes
// no further. Of the address such a line shows nothing after a "?".
//
// NOTHING PRIVATE IS KEPT TO BE PRINTED. Of an address: its first 140 characters, as before (the whole address is
// held only to match the browser's two accounts of one request). No header but a response's Content-Length, as a
// number. No body.
//
// WHO SAYS WHAT. Playwright, by its own object for the request: `asked` (a request), `status` (its response: the status
// line), `finished`, `failed`; and of the workers a tab starts, each by the address of its script: `worker`. The
// browser's own network record over a session of the walk's (CDP `Network.*`), by the browser's id for the request:
// `sent` (requestWillBeSent), `left` (requestWillBeSentExtraInfo: the request was given to a connection), `head`
// (responseReceived), `data` (dataReceived), `ended` (loadingFinished, loadingFailed).
// THE TWO ARE MATCHED BY METHOD AND ADDRESS, the oldest unmatched of each first. Two requests for one address at one
// time may so have each other's lines, which then differ in nothing but the browser's numbers.

/** A request that has had no status for this long: the walk asks the same host itself. One constant. */
export const STUCK_MS = 20000;
/** How many requests of its own the walk makes in a take, at most. */
export const OWN_ASKS_A_TAKE = 3;
/** What the walk's own request asks for. */
export const OWN_PATH = "/common/rootdomain";
/** A request is listed once it has been unanswered for longer than this, */
export const LISTED_OLDER_MS = 3000;
/** the oldest first, and of a window no more than this many; */
export const LISTED_AT_MOST = 12;
/** and of a window's failed requests, the last so many. */
export const FAILED_LISTED = 6;
/** Of a window's workers' own scripts whose end is not told, the last so many are listed. */
export const WORKERS_LISTED = 3;
/** Of a window's unanswered requests of kind script, so many at most have the frame that asked for them fetch them itself. */
export const AGAIN_AT_MOST = 3;
/** How much of an address is printed. */
const SHOWN = 140;

/** The asker, in the three words signin-lib.mjs has for it. */
const ASKER = {
    attached: "the frame that asked is still attached",
    moved: "the frame that asked is still attached, at another address than it asked from",
    gone: "THE FRAME THAT ASKED IS GONE",
};
/** A timer that keeps no process alive. (None is ever called off: when it runs, `stuck` looks at the request as it is then.) */
const unrefd = (fn, ms) => void setTimeout(fn, ms).unref?.();
/** An address without its fragment: what both accounts of a request have. */
const whole = (address) => String(address).split("#")[0];
/** An address as the line of a frame's own fetch shows it: nothing after a "?". */
const bare = (address) => whole(address).split("?")[0].slice(0, SHOWN);
// (Lists by a key, the oldest first: those of one account of a request that the other has not been matched to.)
const put = (lists, key, one) => void (lists.get(key) ?? lists.set(key, []).get(key)).push(one);
const drop = (lists, key, one) => {
    const list = lists.get(key);
    const at = list ? list.indexOf(one) : -1;
    if (at < 0) return;
    list.splice(at, 1);
    if (!list.length) lists.delete(key);
};
const oldest = (lists, key) => {
    const one = lists.get(key)?.[0];
    if (one) drop(lists, key, one);
    return one;
};

/**
 * The record of one take. `now`: the clock, in ms. `later(fn, ms)`: runs `fn` once, that much later.
 * `ask(host)`: the walk's own request to `host` on a new connection; it gives `{ status }` or `{ error }`, in its own
 * time. Without one no request of the walk's own is made. `ours(host)`: whether the host is the chain's; the walk
 * asks no other.
 */
export const requestRecord = ({ now = Date.now, later = unrefd, ask, ours = () => true } = {}) => {
    const windows = [];
    /** How many requests of its own the walk has made in this take. */
    let ownAsks = 0;

    /**
     * `entry` was asked STUCK_MS ago (its one timer: this runs once for a request, and nothing runs it again): where
     * it is still unanswered and has no status, the walk asks its host itself, if it may.
     */
    const stuck = (w, entry) => {
        if (w.open.get(entry.key) !== entry || entry.statusAt !== undefined || !ask) return;
        let host;
        try {
            host = new URL(entry.url).host;
        } catch {
            return;
        }
        if (!ours(host)) return void (entry.own = { not: `${host} is not the chain's` });
        if (ownAsks >= OWN_ASKS_A_TAKE) return void (entry.own = { not: `${OWN_ASKS_A_TAKE} were made in this take already` });
        ownAsks += 1;
        const own = (entry.own = { host, after: now() - entry.at, at: now() });
        const answered = (got) => void (own.answer = { ...got, ms: now() - own.at });
        Promise.resolve()
            .then(() => ask(host))
            .then(
                (got) => answered(typeof got?.status === "number" ? { status: got.status } : { error: String(got?.error ?? "it gave no status").slice(0, 80) }),
                (e) => answered({ error: String(e?.message ?? e).slice(0, 80) }),
            );
    };

    /** What the walk's own request for `entry` came to, for the line under the request's; nothing where none was due. */
    const ownSaid = (entry, at) => {
        const own = entry.own;
        if (!own) return undefined;
        if (own.not) return `no request of the walk's own was made for it: ${own.not}`;
        const made = `the walk's own GET ${OWN_PATH} to ${own.host} on a new connection, ${own.after} ms after that request was asked`;
        if (!own.answer) return `${made}: NOT ANSWERED in the ${at - own.at} ms since (the node has not answered a new connection)`;
        if (own.answer.error !== undefined) return `${made}: NOT ANSWERED after ${own.answer.ms} ms, ${own.answer.error} (the node did not answer a new connection)`;
        return `${made}: answered with status ${own.answer.status} after ${own.answer.ms} ms (the node answers a new connection)`;
    };

    /** The status line of a request that has one, and when it came. (The browser's record can tell of a status line before Playwright tells of the request: no time before 0.) */
    const statusSaid = (entry) => `status ${entry.status} after ${Math.max(0, entry.statusAt - entry.at)} ms`;
    /** A WORKER'S OWN SCRIPT that has its status line (the head of this file): the walk is not told its end, and it is not unanswered. */
    const ownScript = (w, entry) => entry.kind === "script" && entry.statusAt !== undefined && w.workers.has(entry.url);

    /** What is known of an unanswered request, in words. */
    const stateOf = (entry) => {
        const said = [];
        const net = entry.net;
        const head = net?.head;
        if (entry.statusAt === undefined) {
            said.push("no status");
            said.push(!net ? "the browser's own record of it was not matched" : net.left === undefined ? "the browser has not said that it sent it" : `it left the browser ${Math.max(0, net.left - entry.at)} ms after it was asked`);
        } else {
            said.push(`${statusSaid(entry)}, body not ended`);
            if (!head) said.push("protocol and connection not known");
            else {
                said.push(`${head.protocol ?? "protocol not said"}, connection ${head.connectionId ?? "not said"}${head.connectionReused === undefined ? "" : head.connectionReused ? " (used before)" : " (new)"}`);
                const queued = typeof head.began === "number" && typeof net.stamp === "number" ? Math.round((head.began - net.stamp) * 1000) : undefined;
                const phases = [queued === undefined ? "" : `begun ${queued} ms after it was asked for`, head.sent === undefined ? "" : `sent ${head.sent} ms after it was begun`, head.headers === undefined ? "" : `the headers ${head.headers} ms after it was begun`].filter(Boolean);
                if (phases.length) said.push(`by the browser's clock: ${phases.join(", ")}`);
                said.push(`${net.decoded} bytes of its body received (${net.encoded} as they came), Content-Length ${head.length ?? "not given"}`);
            }
        }
        let asker;
        try {
            asker = entry.asker?.();
        } catch {
            asker = undefined;
        }
        said.push(ASKER[asker] ?? "whether the frame that asked is still attached is not known");
        return said.join("; ");
    };

    /**
     * What the frame's own fetch for `entry` came to, in words. `got`, as signin-lib.mjs gives it: `{ gone }` where the
     * frame that asked is no longer attached; else `{ status, ms }`, `{ none, ms }` (no answer within its limit) or
     * `{ error, ms }`, each with `workers`, the addresses of the workers the browser library lists for the frame's page.
     */
    const againSaid = (entry, got) => {
        if (got?.gone) return "the frame that asked is gone, and nothing was asked of it";
        let fetched;
        if (typeof got?.status === "number") fetched = `was answered with status ${got.status} after ${got.ms} ms`;
        else if (got?.none) fetched = `was NOT ANSWERED in ${got.ms} ms`;
        else if (got?.error !== undefined) fetched = `FAILED after ${got.ms} ms: ${String(got.error).slice(0, 80)}`;
        else throw new Error("it gave nothing that can be read");
        const workers = Array.isArray(got.workers) ? got.workers.map(whole) : undefined;
        const lists = !workers ? "which workers the browser library lists for that page was not said" : `the browser library lists ${workers.length} worker(s) of that page${workers.length ? `, ${workers.filter((url) => url === entry.url).length} of them at that script's address` : ""}`;
        return `the frame that asked, fetching it itself past the browser's cache, ${fetched}; ${lists}`;
    };

    /** One window's record. `name`: what the window is called in a line ("A's window"). */
    const window = (name) => {
        const w = { name, open: new Map(), count: { asked: 0, whole: 0, failed: 0 }, failedBy: new Map(), failedLast: [], protocols: new Map(), connections: new Set(), workers: new Set() };
        /** The browser's account of a request, by the browser's id. */
        const ids = new Map();
        /** `left` said of an id before `sent` was (the browser's two events come in either order): when. */
        const early = new Map();
        const unmatched = { asked: new Map(), sent: new Map() };
        const statused = (entry, status, at) => {
            if (entry.statusAt !== undefined) return;
            entry.status = status;
            entry.statusAt = at;
        };
        const matched = (entry, net) => {
            entry.net = net;
            net.entry = entry;
            if (net.head) statused(entry, net.head.status, net.headAt);
        };
        /** The unanswered requests a list has: those unanswered for longer than LISTED_OLDER_MS, in the order they were asked, and no worker's own script. */
        const listed = (at) => [...w.open.values()].filter((entry) => !ownScript(w, entry) && at - entry.at > LISTED_OLDER_MS);
        /** The request is no longer unanswered. Gives its entry, where it was. */
        const closed = (key) => {
            const entry = w.open.get(key);
            if (!entry) return undefined;
            w.open.delete(key);
            if (!entry.net) drop(unmatched.asked, entry.pair, entry);
            return entry;
        };
        Object.assign(w, {
            /** A request was made. `asker()`: "attached", "moved" or "gone", asked when a line is printed. */
            asked(key, { method, kind, url, asker }) {
                const entry = { key, at: now(), kind, what: `${method} ${kind} ${String(url).slice(0, SHOWN)}`, url: whole(url), pair: `${method} ${whole(url)}`, asker };
                w.open.set(key, entry);
                w.count.asked += 1;
                const net = oldest(unmatched.sent, entry.pair);
                if (net) matched(entry, net);
                else put(unmatched.asked, entry.pair, entry);
                later(() => stuck(w, entry), STUCK_MS);
            },
            /** The status line of its response came. */
            status(key, status) {
                const entry = w.open.get(key);
                if (entry) statused(entry, status, now());
            },
            /** Its body ended. */
            finished(key) {
                if (closed(key)) w.count.whole += 1;
            },
            /** It failed, in the browser's word `error`. */
            failed(key, error) {
                const entry = closed(key);
                if (!entry) return;
                w.count.failed += 1;
                w.failedBy.set(error, (w.failedBy.get(error) ?? 0) + 1);
                w.failedLast.push({ what: entry.what, ms: now() - entry.at, error });
                if (w.failedLast.length > FAILED_LISTED) w.failedLast.shift();
            },
            /** The tab started a worker from the script at `url`. (Said before the request for that script is told of, or after: it is looked for when a line is printed.) */
            worker(url) {
                w.workers.add(whole(url));
            },
            /** The browser: the request `id` is to be sent. `stamp`: the browser's own clock then, in seconds. (An id said again is a redirect: what it had stays with the request before.) */
            sent(id, { method, url, stamp }) {
                const before = ids.get(id);
                if (before && !before.entry) drop(unmatched.sent, before.pair, before);
                const net = { pair: `${method} ${whole(url)}`, stamp, decoded: 0, encoded: 0, left: early.get(id) };
                early.delete(id);
                ids.set(id, net);
                const entry = oldest(unmatched.asked, net.pair);
                if (entry) matched(entry, net);
                else put(unmatched.sent, net.pair, net);
            },
            /** The browser: the request `id` was given to a connection. */
            left(id) {
                const net = ids.get(id);
                if (net && net.left === undefined) return void (net.left = now());
                if (early.size >= 2000) early.clear();
                early.set(id, now());
            },
            /** The browser: the response's status line and headers. `head`: status, protocol, connectionId, connectionReused, length (Content-Length), began (the browser's clock, in seconds), sent and headers (ms after it began). */
            head(id, head) {
                const net = ids.get(id);
                if (!net) return;
                net.head = head;
                net.headAt = now();
                const protocol = head.protocol ?? "a protocol not said";
                w.protocols.set(protocol, (w.protocols.get(protocol) ?? 0) + 1);
                if (head.connectionId !== undefined) w.connections.add(head.connectionId);
                if (net.entry) statused(net.entry, head.status, net.headAt);
            },
            /** The browser: bytes of the body came (`decoded`: as the page has them; `encoded`: as they came). */
            data(id, { decoded = 0, encoded = 0 }) {
                const net = ids.get(id);
                if (!net) return;
                net.decoded += decoded;
                net.encoded += encoded;
            },
            /** The browser: the request `id` is over (ended whole, or failed). */
            ended(id) {
                const net = ids.get(id);
                if (!net) return;
                ids.delete(id);
                if (!net.entry) drop(unmatched.sent, net.pair, net);
            },
            /** The requests unanswered for longer than LISTED_OLDER_MS, the oldest first (`open` keeps them in the order they were asked): for how long, which, what is known of each, and the walk's own request where one was due. No worker's own script is among them. */
            held(at = now()) {
                return listed(at).map((entry) => ({ ms: at - entry.at, what: entry.what, state: stateOf(entry), own: ownSaid(entry, at) }));
            },
            /**
             * THE FRAME'S OWN FETCH (the head of this file), for those of `held`'s requests that are of kind script,
             * the oldest first and AGAIN_AT_MOST at most: `again(key, url)` is asked for each in turn (the key the
             * request was asked under, and its whole address, query and all), and one line says what it gave; a last
             * line says how many more there are. NOTHING THROWN GETS OUT of a request's asking: it is said in its line.
             */
            async askedAgain(again, at = now()) {
                const scripts = listed(at).filter((entry) => entry.kind === "script");
                const out = [];
                for (const entry of scripts.slice(0, AGAIN_AT_MOST)) {
                    let said;
                    try {
                        said = againSaid(entry, await again(entry.key, entry.url));
                    } catch (e) {
                        said = `could not ask: ${String(e?.message ?? e).slice(0, 120)}`;
                    }
                    out.push(`GET script ${bare(entry.url)}, unanswered for ${at - entry.at} ms: ${said}`);
                }
                if (scripts.length > AGAIN_AT_MOST) out.push(`and ${scripts.length - AGAIN_AT_MOST} more unanswered of kind script, each asked later than those: not asked`);
                return out;
            },
            /** The workers' own scripts whose end the walk was not told, in the order they were asked: for how long, which, and the status line of each. */
            scripts(at = now()) {
                return [...w.open.values()].filter((entry) => ownScript(w, entry)).map((entry) => ({ ms: at - entry.at, what: entry.what, status: statusSaid(entry) }));
            },
        });
        windows.push(w);
        return w;
    };

    /**
     * THE LIST, as lines: of every window one line of counts, its unanswered requests (`held`, at most LISTED_AT_MOST,
     * each with the walk's own request under it where one was due), the last WORKERS_LISTED of its workers' own
     * scripts whose end was not told (`scripts`), and its last failed requests. `stood`: the window a failed step
     * stood in, which comes first, and every line of an unanswered request and of a worker's own script then says
     * whether it is of that window. Without it (a walk's end) no line says so.
     */
    const said = ({ stood } = {}) => {
        const at = now();
        const out = [];
        for (const w of new Set([...(stood ? [stood] : []), ...windows])) {
            const where = !stood ? "" : w === stood ? ", where the step stood" : ", NOT where the step stood";
            const waits = w.held(at);
            const scripts = w.scripts(at);
            const failures = [...w.failedBy].map(([error, count]) => `${error} ${count}`).join(", ");
            const answers = [...w.protocols].map(([protocol, count]) => `${count} over ${protocol}`).join(", ");
            const apart = scripts.length ? `, ${scripts.length} of a worker's own script, whose end is not told` : "";
            out.push(`${w.name}: ${w.count.asked} requests asked, ${w.count.whole} ended whole, ${w.count.failed} failed${failures ? ` (${failures})` : ""}, ${w.open.size - scripts.length} unanswered (${waits.length} for more than ${LISTED_OLDER_MS} ms)${apart}; the browser's record: ${answers || "no status line"}, on ${w.connections.size} connections`);
            for (const one of waits.slice(0, LISTED_AT_MOST)) {
                out.push(`unanswered for ${one.ms} ms in ${w.name}${where}: ${one.what} — ${one.state}`);
                if (one.own) out.push(`     ${one.own}`);
            }
            if (waits.length > LISTED_AT_MOST) out.push(`and ${waits.length - LISTED_AT_MOST} more unanswered in ${w.name}, each asked later than those`);
            for (const one of scripts.slice(-WORKERS_LISTED)) out.push(`asked ${one.ms} ms ago in ${w.name}${where}: ${one.what} — ${one.status}; a worker's own script: its end is not told to the walk`);
            if (scripts.length > WORKERS_LISTED) out.push(`and ${scripts.length - WORKERS_LISTED} more of a worker's own script in ${w.name}, each asked earlier than those`);
            for (const one of w.failedLast) out.push(`failed after ${one.ms} ms in ${w.name} (${one.error}): ${one.what}`);
        }
        return out;
    };

    return { window, said };
};
