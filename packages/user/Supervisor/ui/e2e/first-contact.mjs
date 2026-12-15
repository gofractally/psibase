// WEBKIT UNDER PLAYWRIGHT ONLY: a request of the supervisor's worker to a host of the network that no document has
// asked yet has no answer there (seen, not explained; Home ui/e2e/safari-walk.mjs has the same lines, in its own
// file). A document asks the host first, when the worker's request fails, and the worker asks again. Nothing of
// this is a page's: it is the walk's, and it does nothing in any other engine.
export const firstContact = async (context, engineName) => {
    if (engineName !== "webkit") return;
    const inWorker = () => {
        const channel = new BroadcastChannel("walk-first-contact");
        const waiting = new Map();
        let n = 0;
        channel.onmessage = (e) => waiting.get(e.data?.done)?.();
        // (The host's socket, which the worker opens later: its host is asked now. And what becomes of each socket is said.)
        channel.postMessage({ ask: ++n, origin: self.location.origin.replace("//supervisor.", "//x-events.") });
        const Socket = self.WebSocket;
        self.WebSocket = class extends Socket {
            constructor(...args) {
                super(...args);
                this.addEventListener("error", () => channel.postMessage({ note: `the worker's socket to ${args[0]} failed` }));
            }
        };
        const real = self.fetch;
        self.fetch = async (...args) => {
            try {
                return await real(...args);
            } catch (e) {
                // (A request that failed, and not one the node refused: it has no answer at all.)
                const url = String(args[0]?.url ?? args[0]);
                const origin = new URL(url, self.location.href).origin;
                const mine = ++n;
                await new Promise((done) => {
                    waiting.set(mine, done);
                    setTimeout(done, 5000);
                    channel.postMessage({ ask: mine, origin });
                });
                waiting.delete(mine);
                return real(...args).catch((again) => {
                    channel.postMessage({ note: `a request of the worker's failed again after a document asked its host: ${url.slice(0, 100)} (${again.message})` });
                    throw again;
                });
            }
        };
    };
    await context.route(/\/assets\/worker-[^/]*\.js$/, async (route) => {
        const response = await route.fetch();
        await route.fulfill({ response, body: `(${inWorker})();\n${await response.text()}` });
    });
    await context.addInitScript(() => {
        if (!location.host.startsWith("supervisor.")) return;
        const channel = new BroadcastChannel("walk-first-contact");
        channel.onmessage = async (e) => {
            if (e.data?.note) console.warn(`walk: ${e.data.note}`);
            if (!e.data?.ask) return;
            // (The events host is reached by a socket: a socket of the document's own is what lets the worker's through.)
            if (new URL(e.data.origin).host.startsWith("x-events."))
                await new Promise((done) => {
                    try {
                        const socket = new WebSocket(`${e.data.origin.replace("https:", "wss:")}/subscribe`);
                        socket.onopen = () => (socket.close(), done());
                        socket.onerror = done;
                        setTimeout(done, 4000);
                    } catch {
                        done();
                    }
                });
            // (A SYNCHRONOUS request: the worker reaches the host after this one, and not after a `fetch`. Seen, not explained.)
            let how;
            try {
                const ask = new XMLHttpRequest();
                ask.open("GET", `${e.data.origin}/common/chainid`, false);
                ask.send();
                how = `answered ${ask.status}`;
            } catch (x) {
                how = `could not be asked: ${x.message}`;
            }
            if (!how.startsWith("answered")) console.warn(`walk: ${e.data.origin} asked by a document for the worker: ${how}`);
            channel.postMessage({ done: e.data.ask });
        };
    });
};

