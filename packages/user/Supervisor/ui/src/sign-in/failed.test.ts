// @vitest-environment node
// What the sign-in pages show for a request that failed (failed.ts:
// account.ts for the sign-up service's routes, owner-tx.ts for packing a
// transaction). A run of `serve` that failed is answered by the node with
// status 500 and the refusal as JSON (doc/consensus/host-api.md, section
// 16); an older node sends the words as text; a service's own error keeps
// its status and body.
import { describe, expect, it } from "vitest";

import { requestFailed, signupFailed } from "./failed";

const hex = (text: string) => Array.from(new TextEncoder().encode(text), (b) => b.toString(16).padStart(2, "0")).join("");
const ABORT = `{"cause":"service","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"${hex("the name is taken")}"},"text":"the name is taken"}`;
const TIMED_OUT = `{"cause":"node","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"01000000"},"text":"transaction timed out"}`;
const PLAIN = "Something went wrong. Try again.";

describe("the sign-up service's routes (account.ts)", () => {
    it("(a) a service's abort and (b) the node's cause: the plain words, never the object", () => {
        expect(signupFailed(500, ABORT)).toBe("the name is taken");
        expect(signupFailed(500, TIMED_OUT)).toBe("transaction timed out");
    });
    it("(c) an older node's 500: the words; a page of HTML, and nothing, are the plain line", () => {
        expect(signupFailed(500, "the name is taken\n")).toBe("the name is taken");
        expect(signupFailed(500, "<html>Bad gateway</html>")).toBe(PLAIN);
        expect(signupFailed(500, "")).toBe(PLAIN);
    });
    it("(d) the service's own error is read first, whatever its status", () => {
        expect(signupFailed(403, `{"error":"Sign-up is closed.","code":"closed"}`)).toBe("Sign-up is closed.");
        expect(signupFailed(500, `{"error":"Sign-up is closed."}`)).toBe("Sign-up is closed.");
        expect(signupFailed(404, "not found")).toBe(PLAIN);
        expect(signupFailed(410, "{}")).toBe(PLAIN);
        expect(signupFailed(400, ABORT)).toBe(PLAIN);
    });
});

describe("packing for a transaction (owner-tx.ts)", () => {
    it("the refusal's plain words, an older node's words, a service's own body, or that it was refused", () => {
        expect(requestFailed(500, ABORT)).toBe("the name is taken");
        expect(requestFailed(500, TIMED_OUT)).toBe("transaction timed out");
        expect(requestFailed(500, "the name is taken\n")).toBe("the name is taken");
        expect(requestFailed(401, "sign-in required")).toBe("sign-in required");
        expect(requestFailed(404, "")).toBe("The network refused the request.");
    });
});
