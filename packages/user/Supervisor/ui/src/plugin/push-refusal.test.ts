// A push the node refused, on its way through this frame: the plugin host
// hands the node's answer to the legacy `transact` plugin under the code
// REFUSED_PUSH (plugin-host.ts); what `finish-tx` returns typed is read
// back here (errors.ts) with its bytes as bytes.
import { describe, expect, it, vi } from "vitest";

import type { Supervisor } from "../supervisor";
import { REFUSED_PUSH, failureWords, getPushRefusal, getRecoverableError, isPush } from "./errors";
import { PluginHost } from "./plugin-host";

const producer = { service: "transact", plugin: "admin" };

describe("the error of finish-tx", () => {
    const refusal = {
        cause: "service",
        trxId: new Uint8Array(32).fill(7),
        actionIndex: 1,
        service: "tokens",
        method: "credit",
        text: "insufficient balance",
        bytes: new Uint8Array([0, 1, 2]),
    };

    it("a refusal is read whether the error is wrapped by the component glue or not", () => {
        const payload = { code: REFUSED_PUSH, producer, message: "insufficient balance", refusal };
        for (const thrown of [payload, { name: "ComponentError", message: "x", payload }]) {
            const read = getPushRefusal(thrown)!;
            expect(read.actionIndex).toBe(1);
            expect([read.service, read.method]).toEqual(["tokens", "credit"]);
            expect(read.bytes).toBeInstanceOf(Uint8Array);
            expect(read.trxId).toBeInstanceOf(Uint8Array);
            expect(failureWords(getRecoverableError(thrown)!)).toBe("insufficient balance");
        }
    });

    it("the node's cause is worded by its code, whatever text came", () => {
        const payload = { code: REFUSED_PUSH, producer, message: "timeout", refusal: { ...refusal, cause: "node", text: "timeout", bytes: new Uint8Array([1, 0, 0, 0]) } };
        expect(failureWords(payload as never)).toBe("The transaction took too long to run.");
    });

    it("a refusal inside the push request itself has no transaction: an id of no bytes", () => {
        const none = { code: REFUSED_PUSH, producer, message: "sender does not exist", refusal: { ...refusal, trxId: new Uint8Array(0), actionIndex: undefined, service: undefined, method: undefined, text: "sender does not exist" } };
        const read = getPushRefusal(none)!;
        expect([read.trxId.length, read.actionIndex]).toEqual([0, undefined]);
        expect(failureWords(none as never)).toBe("sender does not exist");
    });

    it("a failure outside an action names none; an error with no refusal is its message", () => {
        const outside = { code: REFUSED_PUSH, producer, message: "transaction has expired", refusal: { ...refusal, actionIndex: undefined, service: undefined, method: undefined, text: "transaction has expired" } };
        expect(getPushRefusal(outside)!.actionIndex).toBeUndefined();
        const other = { code: 3, producer, message: "Bad response: x" };
        expect(getPushRefusal(other)).toBeUndefined();
        expect(failureWords(other)).toBe("Bad response: x");
        // Bytes that came as anything but bytes are not a refusal.
        expect(getPushRefusal({ ...outside, refusal: { ...refusal, bytes: "000102" } })).toBeUndefined();
    });
});

describe("a push answered with status 500", () => {
    const answer = JSON.stringify({ cause: "service", error: { trxId: "07".repeat(32), actionIndex: 0, service: "tokens", method: "credit", bytes: "00" }, text: "insufficient balance" });

    class FakeXhr {
        status = 500;
        responseText = answer;
        withCredentials = false;
        open() {}
        overrideMimeType() {}
        setRequestHeader() {}
        send() {}
        getResponseHeader() {
            return "application/json";
        }
        getAllResponseHeaders() {
            return "content-type: application/json";
        }
    }

    const request = (path: string) => ({ uri: `https://transact.psibase.localhost${path}`, method: "POST", headers: [], body: { tag: "bytes", val: "x" } });
    const sendNow = (path: string) => {
        vi.stubGlobal("XMLHttpRequest", FakeXhr);
        vi.spyOn(console, "error").mockImplementation(() => {});
        const host = new PluginHost({} as Supervisor) as unknown as { sendRequestNow(req: unknown): unknown };
        try {
            host.sendRequestNow(request(path));
        } catch (e) {
            return e as { code: number; message: string };
        } finally {
            vi.unstubAllGlobals();
            vi.restoreAllMocks();
        }
        throw new Error("the request did not fail");
    };

    it("is handed to the plugin as the node sent it, under REFUSED_PUSH", () => {
        const thrown = sendNow("/push_transaction?wait_for=block");
        expect(thrown.code).toBe(REFUSED_PUSH);
        expect(thrown.message).toBe(answer);
        expect(getRecoverableError(thrown)).toBeDefined();
    });

    it("any other request's 500 is an http error with the node's text", () => {
        const thrown = sendNow("/graphql");
        expect(thrown.code).toBe(0);
        expect(thrown.message).toBe(`Http request error: ${answer}`);
    });

    it("a push is known by its path", () => {
        expect(isPush({ uri: "https://transact.psibase.localhost/push_transaction?wait_for=block" })).toBe(true);
        expect(isPush({ uri: "https://transact.psibase.localhost/common/tapos/head" })).toBe(false);
    });
});
