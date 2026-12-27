// @vitest-environment node
import { describe, expect, it } from "vitest";
import { frame, unpackAnswer } from "./service-fixture";
import { serviceArgs, serviceResult } from "./service-wire";

describe("Supervisor packed service messages", () => {
    const data = Uint8Array.of(0, 255, 123, 0, 34, 128);
    const request = { content_type: "application/pssz", body: data };
    for (const method of ["query", "read", "read_at"]) {
        it(method + " retains a view of the PQL body, including a non-zero offset", () => {
            const bytes = frame(method, { request, at_least: 123 }).packed!;
            const storage = new Uint8Array(bytes.length + 17);
            storage.set(bytes, 3);
            const args = serviceArgs(method, storage.subarray(3, 3 + bytes.length));
            if (!args.request) throw Error("wrong request");
            expect(args.request.body.buffer).toBe(storage.buffer);
            expect(args.request).toEqual(request);
            expect(args.at_least).toBe(method === "read_at" ? 123 : 0);
            const result = method === "query" ? data : { body: data, block: { number: 123, id: "a" } };
            const host = { serviceCalls: new Map([[4, method]]) };
            expect(unpackAnswer(host, 4, "ok", serviceResult(method, result))).toEqual(result);
        });
    }
    it("retains action and evidence bytes and returns only the selected action results", () => {
        const actions = [{ service: "demo", method: "publish", data }];
        const evidence = [{ verify_service: "verify", claim: data, proof: data }];
        const packed = frame("submit", { actions, evidence, own: [0] }).packed!;
        const args = serviceArgs("submit", packed);
        if (!args.actions) throw Error("wrong request");
        expect(args.actions[0]!.data.buffer).toBe(packed.buffer);
        expect(args.evidence![0]!.proof.buffer).toBe(packed.buffer);
        expect(args.own).toEqual([0]);
        const result = { id: "receipt", block: null, answers: [data] };
        expect(unpackAnswer({ serviceCalls: new Map([[5, "submit"]]) }, 5, "ok", serviceResult("submit", result))).toEqual(result);
    });
    it("fails closed for unknown operations, truncated records and text", () => {
        expect(() => serviceArgs("upload", data)).toThrow();
        expect(() => serviceArgs("submit", new Uint8Array(1))).toThrow();
        expect(() => serviceArgs("read", new TextEncoder().encode('{"request":{}}'))).toThrow();
        expect(() => serviceResult("unknown", {})).toThrow();
    });
});
