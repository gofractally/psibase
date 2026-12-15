// walk-limit.mjs: A WALK ENDS. A browser that hangs (a page that never answers, a navigation that never ends) must end
// the run with a FAILED line and an exit code, so that whatever runs the walk goes on (and restores what it changed):
// seen once, a walk sat for hours after a timed-out navigation because the line that reports a failure asked the hung
// page a question with no limit of its own.
//
//   const limit = walkLimit({ name: "roles", page, log: p.log, failed: () => failed });
//   limit.said();              // at each line the walk says: the step's own limit starts again
//   await limit.within(promise, ms, otherwise)   // a question of the page that must not wait for ever
//   limit.done();              // the walk is over: no limit any more
//
// TWO LIMITS: the whole walk (WALK_LIMIT_S, default 900 s) and one step, the time between two lines said
// (WALK_STEP_LIMIT_S, default 300 s). When either is passed the walk says FAILED AT, WHAT WAS PENDING (the address
// of each frame of the page, and each request that was sent and has neither finished nor failed, the ones the walk
// itself intercepts marked), the count, and exits 1 at once: it does not ask the browser anything again.
export const walkLimit = ({ name, page, log = [], failed = () => 0, wholeS = Number(process.env.WALK_LIMIT_S) || 900, stepS = Number(process.env.WALK_STEP_LIMIT_S) || 300 }) => {
    /** Every request of the page (all its frames) that is out: when it was sent, and whether the walk intercepts it. */
    const out = new Map();
    const intercepted = new WeakSet();
    const frameOfRequest = (request) => {
        try {
            return request.frame().url().slice(0, 120);
        } catch {
            return "(no frame)";
        }
    };
    page.on("request", (request) => out.set(request, { at: Date.now(), method: request.method(), url: request.url().slice(0, 160), frame: frameOfRequest(request) }));
    page.on("requestfinished", (request) => out.delete(request));
    page.on("requestfailed", (request) => out.delete(request));
    let last = "(nothing said yet)";
    let over = false;
    const pending = () => {
        const now = Date.now();
        const frames = (() => {
            try {
                return page.frames().map((f) => f.url().slice(0, 120));
            } catch {
                return ["(the page's frames could not be listed)"];
            }
        })();
        const requests = [...out.entries()].map(([request, r]) => `${r.method} ${r.url} (sent ${Math.round((now - r.at) / 1000)} s ago, from ${r.frame}${intercepted.has(request) ? ", INTERCEPTED BY THE WALK" : ""})`);
        return `the page's frames: ${JSON.stringify(frames)}\nrequests sent and not answered (${requests.length}):\n${requests.slice(0, 40).join("\n") || "(none)"}\nthe console's last lines:\n${log.slice(-15).join("\n").slice(0, 2500)}`;
    };
    const end = (which) => {
        if (over) return;
        over = true;
        console.log(`FAILED AT ${name}: the walk exceeded ${which}; the last line said: ${last.slice(0, 200)}`);
        console.log(pending());
        console.log(`${failed() + 1} failed`);
        process.exit(1);
    };
    const whole = setTimeout(() => end(`its limit of ${wholeS} s`), wholeS * 1000);
    let step = setTimeout(() => end(`a step's limit of ${stepS} s`), stepS * 1000);
    return {
        /** A line was said: the next step's limit starts. */
        said: (words = "") => {
            last = String(words);
            clearTimeout(step);
            if (!over) step = setTimeout(() => end(`a step's limit of ${stepS} s`), stepS * 1000);
        },
        /** `promise`, or `otherwise` after `ms`: for a question of the page that has no limit of its own. */
        within: (promise, ms, otherwise) => Promise.race([Promise.resolve(promise).catch(() => otherwise), new Promise((r) => setTimeout(() => r(otherwise), ms))]),
        /** A request the walk's own route holds or fails: said so in the report. */
        intercepts: (request) => void intercepted.add(request),
        pending,
        done: () => {
            over = true;
            clearTimeout(whole);
            clearTimeout(step);
        },
    };
};
