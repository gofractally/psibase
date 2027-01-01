import { describe, expect, it, vi } from "vitest";
import { methodToNumber } from "../../../../../external/psio/js/src/compress-name";
import { accountNumber } from "../../../../shared-ui/lib/account-codec";
import { packSignedTransaction, packTransaction } from "../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { describeProof, proofDesk } from "./proved-send";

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
        host.revoke("example");
        await host.request(scope, proof());
        scope.frame.dispatchEvent(new Event("load"));
        await host.request(scope, proof());
        host.forget();
        await host.request(scope, proof());
        expect(ask).toHaveBeenCalledTimes(7);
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
