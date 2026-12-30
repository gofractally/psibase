import RunnerWorker from "./runner-worker.ts?worker&inline";
import { RUNNER_PORT } from "./wire";

let worker: Worker | undefined;

/** Safety: the port is taken once, from the vault's own frame directly above, and goes to the worker unread. */
window.addEventListener("message", (event: MessageEvent) => {
    const port = event.ports[0];
    if (worker || event.source !== window.parent || event.origin !== location.origin || event.data?.type !== RUNNER_PORT || !port) return;
    worker = new RunnerWorker();
    worker.postMessage({ port }, [port]);
});
