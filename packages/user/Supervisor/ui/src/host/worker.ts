/// <reference lib="webworker" />
// PLAN A: the host of client plugins in a SharedWorker of the supervisor's
// origin, one per user and chain (the worker's name), shared by every tab of
// that user: one set of plugins, one event socket. See remote.ts.
import { makeDeps } from "./deps";
import { ClientHost } from "./host";
import { APP_PLACEHOLDER, type FromHost, type ToHost, serveHost } from "./remote";

declare const self: SharedWorkerGlobalScope;

const connect = serveHost(
    async (hello, services) =>
        new ClientHost(
            await makeDeps({
                user: hello.user,
                token: services.token,
                chain: hello.chain,
                // Told apart from every host a page may have talked to before.
                session: Date.now(),
                sibling: (app, path) => hello.siblingTemplate.replace(APP_PLACEHOLDER, app).replace(/\/$/, "") + path,
                submit: services.submit,
                refused: services.refused,
                log: (line) => console.debug(`client host (worker): ${line}`),
            }),
        ),
    // Granted exactly when the frame that holds it is gone.
    (lock, run) => void navigator.locks.request(lock, async () => run()),
);

self.onconnect = (event) => {
    const port = event.ports[0];
    connect({
        post: (message: FromHost) => port.postMessage(message),
        onMessage: (handler) => {
            port.onmessage = (e: MessageEvent<ToHost>) => handler(e.data);
        },
    });
};
