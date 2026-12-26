import { describe, expect, it } from "vitest";

import { localFullNode } from "./pwa-node";

describe("a browser on a local full node", () => {
    const stamp = { "Psibase-Block": "90014", "Psibase-Block-Id": "00015f9e" + "a".repeat(56) };
    const reply = (fields: Record<string, string> = stamp) => ({ ok: true, redirected: false, headers: new Headers(fields) });
    it("recognizes a direct loopback node reply", () => {
        for (const host of ["localhost", "home.tix31.localhost", "Home.LocalHost.", "127.0.0.1", "127.23.5.8", "[::1]", "::1", "home.pside.test"]) {
            const local = localFullNode(host, reply());
            expect(local, host).toBe(true);
        }
    });
    it("rejects hosted nodes, LANs, lookalikes and unknown addresses", () => {
        for (const host of ["home.example.org", "192.168.1.1", "10.0.0.1", "notlocalhost", "home.localhost.example", "127.0.0.1.example", "127.0.1.999", "home.pside.test.example", "other.pside.test", ""]) {
            const local = localFullNode(host, reply());
            expect(local, host).toBe(false);
        }
    });
    it("does not infer a full node from a host alone, a failed or redirected response, light mode or a malformed stamp", () => {
        for (const response of [
            reply({}), { ...reply(), ok: false }, { ...reply(), redirected: true },
            reply({ ...stamp, "Psibase-Light": "verified" }), reply({ ...stamp, "Psibase-Light": "unverified" }),
            reply({ "Psibase-Block": "90014" }), reply({ ...stamp, "Psibase-Block": "90013" }),
            reply({ ...stamp, "Psibase-Block-Id": "00015f9e" }),
        ]) expect(localFullNode("home.network.localhost", response)).toBe(false);
    });
});
