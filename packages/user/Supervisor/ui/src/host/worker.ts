/// <reference lib="webworker" />
// PLAN A: the host of client plugins in a SharedWorker of the supervisor's
// origin, one per user and chain (the worker's name), shared by every tab of
// that user: one set of plugins, one event socket. See remote.ts.
import { loadBroker, makeDeps } from "./deps";
import { ClientHost } from "./host";
import { APP_PLACEHOLDER, type FromHost, type ToHost, serveHost, transferOf } from "./remote";
import { workerProofs } from "./signed-page";
import { setProofsPage } from "./signed-proofs";
import { browserSigned } from "./signed-rows";

declare const self: SharedWorkerGlobalScope;

// The broker is asked for before anybody has connected: it is this origin's
// own file and the same for every user, and what a frame says first (who the
// user is, their token) is not needed to fetch it.
void loadBroker(new URL("/supervisor.wasm", self.location.href).href).catch(() => undefined);

const connect = serveHost(
    async (hello, services) => {
        /** The address of `path` at `app`'s host on this network. */
        const sibling = (app: string, path: string) => hello.siblingTemplate.replace(APP_PLACEHOLDER, app).replace(/\/$/, "") + path;
        const deps = await makeDeps({
            user: hello.user,
            ...(hello.told ? { told: hello.told } : {}),
            token: services.token,
            chain: hello.chain,
            // Told apart from every host a page may have talked to before.
            session: Date.now(),
            sibling,
            submit: services.submit,
            refused: services.refused,
            outside: services.outside,
            appKeys: services.appKeys,
            // (A worker's own refused making collects only the worker: the memories in the way are its pages'.)
            makeRoom: services.makeRoom,
            log: (line) => console.debug(`client host (worker): ${line}`),
        });
        // WHAT THIS WORKER ASKS A NODE FOR PROOFS WITH (./signed-page.ts): it sends the request itself, as its user, with
        // the user's token as it is then, at the `transact` host's `/tx_proof`. Its host's event socket starts the
        // passes (host.ts: the node's fork notice; a connection lost that speaks again), and nothing else does here.
        setProofsPage(workerProofs({ user: hello.user, chain: hello.chain, store: browserSigned(), token: services.token, url: sibling("transact", "/tx_proof") }));
        return new ClientHost(deps);
    },
    // Granted when the frame that holds it gave it up, or is gone, or its document is kept by the browser (remote.ts, the top).
    (lock, run) => void navigator.locks.request(lock, async () => run()),
    undefined,
    // WHOSE THE TOKEN IS, as the node says of any request that carries it (`/common/whoami`, at this origin's own
    // host, with the token alone: no cookie). A token given up is nobody's; the node refusing the request says the
    // same. Anything else (no answer, a node from before `whoami`) is not known.
    async (hello, token) => {
        try {
            const res = await fetch(hello.siblingTemplate.replace(APP_PLACEHOLDER, "supervisor").replace(/\/$/, "") + "/common/whoami", {
                headers: { Authorization: `Bearer ${token}` },
                credentials: "omit",
                cache: "no-store",
            });
            if (res.status === 401 || res.status === 403) return false;
            if (!res.ok) return undefined;
            const said = (await res.json()) as { account?: unknown } | null;
            if (!said || !("account" in said)) return undefined;
            return said.account === hello.user;
        } catch {
            return undefined;
        }
    },
    // No frame is on this host any more AND EACH LEFT BY ITS OWN WORD (remote.ts `lastGone`): the worker ends, and
    // every plugin instance with it. The account entered again is another worker of the same name. (Where a frame
    // went with no word, the worker lives on, with nothing of its user in it, until the browser ends it.)
    () => self.close(),
);

self.onconnect = (event) => {
    const port = event.ports[0];
    connect({
        post: (message: FromHost) => port.postMessage(message, transferOf(message)),
        onMessage: (handler) => {
            port.onmessage = (e: MessageEvent<ToHost>) => handler(e.data);
        },
    });
};
