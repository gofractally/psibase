import { describe, expect, it, vi } from "vitest";
import { deferAutomaticReload, followWorkers } from "./worker-updates";

function setup(controlled: boolean) {
    const old = Object.assign(new EventTarget(), {state: "activated"});
    const next = Object.assign(new EventTarget(), {state: "installing"});
    const container = Object.assign(new EventTarget(), {controller: controlled ? old : null});
    const registration = Object.assign(new EventTarget(), {installing: next, waiting: null});
    const actions = {first: vi.fn(), replaced: vi.fn(), waiting: vi.fn()};
    const attach = followWorkers(container as unknown as ServiceWorkerContainer, actions);
    attach(registration as unknown as ServiceWorkerRegistration);
    registration.dispatchEvent(new Event("updatefound"));
    return {container, next, actions};
}

describe("Home worker activation", () => {
    it("does not reload on the first claim even with WebKit's early controller", () => {
        const {container, next, actions} = setup(false);
        container.controller = next;
        next.state = "installed";
        next.dispatchEvent(new Event("statechange"));
        container.dispatchEvent(new Event("controllerchange"));
        expect(actions.waiting).not.toHaveBeenCalled();
        expect(actions.first).toHaveBeenCalledOnce();
        expect(actions.replaced).not.toHaveBeenCalled();
    });
    it("defers replacements while a one-use handoff is held", () => {
        const {container, next, actions} = setup(true);
        const lock = new AbortController();
        deferAutomaticReload(lock.signal);
        try {
            next.state = "installed";
            next.dispatchEvent(new Event("statechange"));
            expect(actions.waiting).toHaveBeenCalledWith(next, false, true);
            container.controller = next;
            container.dispatchEvent(new Event("controllerchange"));
            expect(actions.replaced).toHaveBeenCalledWith(true);
        } finally { lock.abort(); }
    });
    it("keeps ordinary update behavior after the handoff", () => {
        const {container, next, actions} = setup(true);
        const lock = new AbortController();
        deferAutomaticReload(lock.signal);
        lock.abort();
        next.state = "installed";
        next.dispatchEvent(new Event("statechange"));
        expect(actions.waiting).toHaveBeenCalledWith(next, false, false);
        container.controller = next;
        container.dispatchEvent(new Event("controllerchange"));
        expect(actions.replaced).toHaveBeenCalledWith(false);
    });
});
