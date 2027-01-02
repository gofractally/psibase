// A first installation can already appear as navigator.serviceWorker.controller
// when WebKit reports "installed". It must never request its own takeover.
// Compare against the controller from *before* installation, and let only a
// real replacement trigger an update. Never reload a one-use handoff.
const held = new Set<AbortSignal>();
export function deferAutomaticReload(signal: AbortSignal) {
    if (signal.aborted || held.has(signal)) return;
    held.add(signal);
    signal.addEventListener("abort", () => held.delete(signal), {once: true});
}

export function followWorkers(workers: ServiceWorkerContainer, events: {
    first(): void;
    replaced(deferred: boolean): void;
    waiting(worker: ServiceWorker, atStart: boolean, deferred: boolean): void;
}) {
    let current = workers.controller;
    workers.addEventListener("controllerchange", () => {
        const previous = current;
        current = workers.controller;
        if (!current || current === previous) return;
        if (!previous) return events.first();
        events.replaced(held.size > 0);
    });
    return (registration: ServiceWorkerRegistration) => {
        const consider = (candidate: ServiceWorker, atStart: boolean) => {
            if (current && candidate !== current && candidate !== workers.controller)
                events.waiting(candidate, atStart, held.size > 0);
        };
        if (registration.waiting) consider(registration.waiting, true);
        registration.addEventListener("updatefound", () => {
            const next = registration.installing;
            if (!current || !next || next === current) return;
            next.addEventListener("statechange", () => {
                if (next.state === "installed") consider(next, false);
            });
        });
    };
}
