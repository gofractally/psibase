import { describe, expect, it } from "vitest";

import { checkPageCall } from "./host";
import { evaluate, type PowExports, TICKET_BYTES } from "./pow";

describe("SHA-256 checkpoints", () => {
    it("accepts exactly the 2,048 page-aligned digest slots", () => {
        for (let out = 0; out <= 65_504; out += 32) checkPageCall(0, 65_536, out);
        for (const out of [-32, 1, 31, 33, 65_505, 65_536, 3.5, NaN]) {
            expect(() => checkPageCall(0, 65_536, out)).toThrow();
        }
        expect(() => checkPageCall(1, 65_535, 0)).toThrow();
        expect(() => checkPageCall(0, 65_535, 0)).toThrow();
        expect(() => checkPageCall(0, 65_537, 0)).toThrow();
    });

    it("reads result globals only after a suspended run completes", async () => {
        let complete = false;
        const module: PowExports = {
            gas_limit: () => 22,
            run: async () => {
                await Promise.resolve();
                complete = true;
                return 11n;
            },
            gas_used: () => complete ? 17 : 0,
            completed: () => Number(complete),
            output_hi: () => complete ? 33n : 0n,
        };
        const result = await evaluate(module, new Uint8Array(TICKET_BYTES), 1n);
        expect(result).toMatchObject({ low: 11n, high: 33n, gas: 17 });
    });
});
