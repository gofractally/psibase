// WHAT A NEW ACCOUNT'S FIRST TRANSACTION IS TO CARRY FOR THE APP, AS ONE DIGEST (activation-digest.ts).
import { describe, expect, it } from "vitest";

import { activationDigest } from "./activation-digest";

describe("the digest of what the app asked to have sent", () => {
    const ASKED = { app: "shop", method: "confirm", data: Uint8Array.of(1, 2, 3) };

    it("IS OF THE THREE AS THREE: the same letters and bytes cut otherwise between the service, the action and the arguments give another digest each time, and the same three give the same 64 hex letters", () => {
        const cuts = [
            ASKED,
            { app: "shopc", method: "onfirm", data: Uint8Array.of(1, 2, 3) },
            { app: "sho", method: "pconfirm", data: Uint8Array.of(1, 2, 3) },
            { app: "shop", method: "confirm\u0001", data: Uint8Array.of(2, 3) },
            { app: "shop", method: "confirm", data: Uint8Array.of(1, 2, 3, 0) },
        ].map(activationDigest);
        expect([new Set(cuts).size, activationDigest({ ...ASKED, data: Uint8Array.of(1, 2, 3) }) === cuts[0], /^[0-9a-f]{64}$/.test(cuts[0])]).toEqual([5, true, true]);
    });
});
