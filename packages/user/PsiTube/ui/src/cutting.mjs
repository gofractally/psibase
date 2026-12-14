// THE PAGE'S SIDE OF THE CUTTER: starts the cutter's thread for one file, hands what it makes to `sink` one piece at
// a time, and ENDS THE THREAD when it has said nothing for `quiet_ms` while it was its turn (a file that makes the
// reading never end is given up, in words: `Refusal("stopped")`), when it is done, and when the page gives up.
import { Refusal } from "./cut.mjs";

/** How long the cutter's thread may say nothing while it is its turn. (Its longest step reads one segment: 1 MB.) */
export const QUIET_MS = 20_000;

/**
 * `sink.init(bytes)`, `sink.segment(bytes, duration_ms, n, of)`: each awaited before the next piece is made.
 * Answers what the cutter said of the video. Throws a `Refusal` (the file's fault, said in words), or whatever a
 * sink threw. `options.worker`: the thread's address; `options.quiet_ms`.
 */
export const cutFile = (file, sink, { worker = new URL("./cut-worker.mjs", import.meta.url), quiet_ms = QUIET_MS } = {}) =>
    new Promise((done, fail) => {
        const thread = new Worker(worker, { type: "module" });
        let watch = 0;
        const end = (how, what) => {
            clearTimeout(watch);
            thread.terminate();
            how(what);
        };
        // (The clock runs only while the thread owes an answer: not while the page stores a piece.)
        const wait = () => (watch = setTimeout(() => end(fail, new Refusal("stopped")), quiet_ms));
        thread.addEventListener("error", (event) => end(fail, new Error(`the cutter did not start: ${event.message ?? "its file could not be loaded"}`)));
        thread.addEventListener("message", async ({ data }) => {
            clearTimeout(watch);
            if (data.done) return end(done, data.done);
            if (data.refused) return end(fail, new Refusal(data.refused.code, data.refused.about));
            if (data.failed) return end(fail, new Error(data.failed));
            try {
                if (data.init) await sink.init(data.init);
                else await sink.segment(data.segment, data.duration_ms, data.n, data.of);
            } catch (error) {
                return end(fail, error);
            }
            thread.postMessage({ taken: true });
            wait();
        });
        thread.postMessage({ file });
        wait();
    });
