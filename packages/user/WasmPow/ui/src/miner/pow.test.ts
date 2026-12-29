import { describe, expect, it } from "vitest";

import { evaluate, leadingZeroBits, toHex, type PowExports } from "./pow";

describe("verifier transcript", () => {
    it("matches the public Rust verifier vector byte for byte", async () => {
        // verify/src/lib.rs::public_ticket_vector. The mock checks the exact
        // i64 input; the real V8 generated-module run is checked separately.
        const ticket = new Uint8Array(49);
        ticket.fill(1, 0, 32);
        ticket[32] = 4;
        new DataView(ticket.buffer).setBigUint64(33, 1n, true);
        new DataView(ticket.buffer).setBigUint64(41, 7n, true);
        const module: PowExports = {
            gas_limit: () => 1_972_630,
            run: (input, fuel) => {
                expect(input).toBe(BigInt.asIntN(64, 9_646_282_161_908_152_533n));
                expect(fuel).toBe(1_972_630);
                return BigInt.asIntN(64, 12_102_948_571_084_305_122n);
            },
            output_hi: () => BigInt.asIntN(64, 10_510_541_776_063_265_598n),
            gas_used: () => 1_960_486,
            completed: () => 1,
        };
        const share = await evaluate(module, ticket, 14n);
        expect(share.gas).toBe(1_960_486);
        expect(toHex(share.digest)).toBe("0e47b41cae2c61643d43a9d9f57381d5560cc1dc0f871d6020ef5bfbd8f896e0");
        expect(leadingZeroBits(share.digest)).toBe(4);
    });
});
