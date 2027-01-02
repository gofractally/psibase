import { describe, expect, it, vi } from "vitest";
import { methodToNumber } from "../../../../../external/psio/js/src/compress-name";
import { accountNumber } from "../../../../shared-ui/lib/account-codec";
import { packSignedTransaction, packTransaction } from "../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { describeProof, forwardProof, proofDesk } from "./proved-send";

function proof() {
    return packSignedTransaction(packTransaction({
        tapos: {expiration: 50n, refBlockIndex: 1, flags: 0, claimBudget: 100},
        actions: [{ sender: accountNumber("bob"), service: accountNumber("tokens"),
                    method: methodToNumber("transfer"), rawData: Uint8Array.of(7) }],
        claims: [{verifier: new Uint8Array(32), rawData: Uint8Array.of(1)}],
    }), [new Uint8Array(64)]).slice();
}

function example() {
    const ask = vi.fn(async (): Promise<"once" | "deny" | "allow" | undefined> => "once");
    const send = vi.fn(async () => ({status: 200, applied: true}));
    const host = proofDesk(ask, send);
    const scope = { app: "example", person: "alice", frame: new EventTarget() as HTMLIFrameElement, current: () => true };
    return { ask, send, host, scope };
}
describe("independent app signatures", () => {
    it("shows sender and actions from the exact signed bytes", () => {
        expect(describeProof(proof())).toEqual(["@bob → @tokens · transfer (1 byte)"]);
        for (const bad of [new Uint8Array(16385), proof().subarray(1), proof().slice(0, 12), [], ""]) expect(describeProof(bad)).toBeUndefined();
    });
    it("once applies only to that request, and refusal cannot send", async () => {
        const { ask, send, host, scope } = example();
        ask.mockResolvedValueOnce("once").mockResolvedValueOnce("deny");
        expect((await host.request(scope, proof())).applied).toBe(true);
        await host.request(scope, proof());
        await host.request(scope, proof());
        expect(ask).toHaveBeenCalledTimes(2);
        expect(send).toHaveBeenCalledTimes(1);
        expect(send).toHaveBeenCalledWith("example", proof(), expect.any(Function), expect.any(AbortSignal), "alice");
    });
    it("scopes trust to the account, app and current document, and revocation takes effect immediately", async () => {
        const { ask, host, scope } = example();
        ask.mockResolvedValue("allow");
        for (let i = 0; i < 2; i++) await host.request(scope, proof());
        expect(ask).toHaveBeenCalledTimes(1);
        for (const change of [{app: "other"}, {person: "carol"}, {frame: example().scope.frame}])
            await host.request({...scope, ...change}, proof());
        expect(ask).toHaveBeenCalledTimes(4);
        // The loop just replaced the example grant with a different frame's.
        // Restore it and prove it is live immediately before revoking it.
        await host.request(scope, proof());
        await host.request(scope, proof());
        expect(ask).toHaveBeenCalledTimes(5);
        host.revoke("example");
        await host.request(scope, proof());
        expect(ask).toHaveBeenCalledTimes(6);
        scope.frame.dispatchEvent(new Event("load"));
        await host.request(scope, proof());
        host.forget();
        await host.request(scope, proof());
        expect(ask).toHaveBeenCalledTimes(8);
    });
    it("does not transfer an approval to a replacement frame or a second request", async () => {
        const { ask, send, host, scope } = example();
        const holding = host.request(scope, proof());
        await host.request(scope, proof());
        expect(ask).toHaveBeenCalledTimes(1);
        await holding;
        const later = host.request(scope, proof());
        host.forget(scope.frame);
        await later;
        await host.request({...scope, current: () => false}, proof());
        await host.request(scope, Uint8Array.of(1));
        expect(send).toHaveBeenCalledTimes(1);
    });
});

describe("a signed transaction handed to Supervisor", () => {
    for (const outcome of ["no frame", "slow block", "no answer", "closed", "unknown"]) {
        it(outcome, async () => {
            vi.useFakeTimers();
            const reply = { onmessage: (_event: { data: unknown }) => {}, close() {} };
            const postMessage = vi.fn();
            class Frame {
                src = "https://supervisor.example.test/host.html";
                contentWindow = { postMessage };
                dataset = { ready: "1" };
            }
            try {
                vi.stubGlobal("window", globalThis);
                vi.stubGlobal("location", new URL("https://home.example.test/"));
                vi.stubGlobal("HTMLIFrameElement", Frame);
                vi.stubGlobal("document", { body: {}, getElementById: () => outcome === "no frame" ? null : new Frame() });
                vi.stubGlobal("MutationObserver", class { observe() {} disconnect() {} });
                vi.stubGlobal("MessageChannel", class { port1 = reply; port2 = { close() {} }; });
                const stop = new AbortController();
                const result = forwardProof("tokens", proof(), () => true, stop.signal, "alice");
                vi.advanceTimersByTime(21000);
                if (outcome === "no frame") {
                    expect(postMessage).not.toHaveBeenCalled();
                    expect((await result).error).toContain("did not send");
                } else {
                    expect(postMessage).toHaveBeenCalledTimes(1);
                    if (outcome === "slow block") {
                        reply.onmessage({ data: { status: 200, applied: true } });
                        expect((await result).applied).toBe(true);
                    } else {
                        if (outcome === "closed") stop.abort();
                        if (outcome === "no answer") vi.advanceTimersByTime(100000);
                        if (outcome === "unknown") reply.onmessage({ data: { status: 0 } });
                        expect((await result).error).toContain("Check Activity");
                    }
                }
                expect(vi.getTimerCount()).toBe(0);
            } finally {
                vi.unstubAllGlobals();
                vi.useRealTimers();
            }
        });
    }
    it("asks whether its caller still stands before the bytes leave and again as the answer arrives, and says which; an answer that arrives where the caller says no is not handed on", async () => {
        vi.useFakeTimers();
        const reply = { onmessage: (_event: { data: unknown }) => {}, close() {} };
        const postMessage = vi.fn();
        class Frame {
            src = "https://supervisor.example.test/host.html";
            contentWindow = { postMessage };
            dataset = { ready: "1" };
        }
        try {
            vi.stubGlobal("window", globalThis);
            vi.stubGlobal("location", new URL("https://home.example.test/"));
            vi.stubGlobal("HTMLIFrameElement", Frame);
            vi.stubGlobal("document", { body: {}, getElementById: () => new Frame() });
            vi.stubGlobal("MutationObserver", class { observe() {} disconnect() {} });
            vi.stubGlobal("MessageChannel", class { port1 = reply; port2 = { close() {} }; });
            const asked: string[] = [];
            const result = forwardProof("tokens", proof(), (at) => (asked.push(at), at === "send"), new AbortController().signal, "alice");
            reply.onmessage({ data: { status: 200, applied: true } });
            expect([await result, asked, postMessage.mock.calls.length, vi.getTimerCount()]).toEqual([{ status: 0, error: "No confirmation. Check Activity before trying again." }, ["send", "answer"], 1, 0]);
        } finally {
            vi.unstubAllGlobals();
            vi.useRealTimers();
        }
    });
});
