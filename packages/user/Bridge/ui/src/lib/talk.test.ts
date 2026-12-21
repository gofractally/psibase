import { describe, expect, it } from "vitest";

import { askerOfSite, bridgeOrigin, checkAddress, dockFrom, newId, providerOf, providerOfSite, readMessage, receiverAt } from "./talk";

const chain = "ab".repeat(32);
const id = "0123456789abcdef01234567";

describe("the messages between the two pages", () => {
    it("reads each of the eight shapes and gives back only what the shape has", () => {
        expect(readMessage({ bridge: 1, type: "ask", id, fromChain: chain, body: "AD4_-x" })).toEqual({ bridge: 1, type: "ask", id, fromChain: chain, body: "AD4_-x" });
        expect(readMessage({ bridge: 1, type: "heard", id })).toEqual({ bridge: 1, type: "heard", id });
        expect(readMessage({ bridge: 1, type: "answer", id, ok: true, chain })).toEqual({ bridge: 1, type: "answer", id, ok: true, chain });
        expect(readMessage({ bridge: 1, type: "post", id, fromChain: chain, seq: "7", body: "AD4", proof: null })).toEqual({ bridge: 1, type: "post", id, fromChain: chain, seq: "7", body: "AD4", proof: null });
        // A PROOF IS BYTES, as it is from the sending network's plugin to the receiving one's: text is not read as one.
        expect(readMessage({ bridge: 1, type: "post", id, fromChain: chain, seq: "7", body: "AD4", proof: Uint8Array.from([0, 1, 2]) })?.type).toBe("post");
        expect(readMessage({ bridge: 1, type: "post", id, fromChain: chain, seq: "7", body: "AD4", proof: "AAEC" })).toBeNull();
        expect(readMessage({ bridge: 1, type: "post", id, fromChain: chain, seq: "7", body: "AD4", proof: new Uint8Array(0) })).toBeNull();
        expect(readMessage({ bridge: 1, type: "post", id, fromChain: chain, seq: "7", body: "AD4", proof: [0, 1, 2] })).toBeNull();
        expect(readMessage({ bridge: 1, type: "posted", id, ok: false, by: "" })).toEqual({ bridge: 1, type: "posted", id, ok: false, by: "" });
        // WHO DELIVERED IT: an account's name, or nothing. Anything else is not read.
        expect(readMessage({ bridge: 1, type: "posted", id, ok: true, by: "other111" })).toEqual({ bridge: 1, type: "posted", id, ok: true, by: "other111" });
        expect(readMessage({ bridge: 1, type: "posted", id, ok: true, by: "Other 111" })).toBeNull();
        expect(readMessage({ bridge: 1, type: "posted", id, ok: true })).toBeNull();
        expect(readMessage({ bridge: 1, type: "want", id, changes: 3 })).toEqual({ bridge: 1, type: "want", id, changes: 3 });
        expect(readMessage({ bridge: 1, type: "here", id })).toEqual({ bridge: 1, type: "here", id });
        expect(readMessage({ bridge: 1, type: "fresh", id })).toEqual({ bridge: 1, type: "fresh", id });
        expect(readMessage({ bridge: 1, type: "here", id, more: 1 })).toBeNull();
        for (const changes of [-1, 1.5, "3", 2 ** 32, null]) expect(readMessage({ bridge: 1, type: "want", id, changes })).toBeNull();
    });

    it("reads nothing else", () => {
        const good = { bridge: 1, type: "answer", id, ok: true, chain };
        for (const bad of [
            null,
            "answer",
            [good],
            { ...good, bridge: 2 },
            { ...good, type: "yes" },
            { ...good, id: "short" },
            { ...good, id: "has a space in it" },
            { ...good, ok: "yes" },
            { ...good, chain: "AB".repeat(32) },
            { ...good, chain: chain.slice(2) },
            // A reason, or anything more than the shape, is not a yes or no.
            { ...good, why: "its receiver is not an account here" },
            { bridge: 1, type: "answer", id, ok: true },
            { bridge: 1, type: "ask", id, fromChain: chain, body: "" },
            { bridge: 1, type: "ask", id, fromChain: chain, body: "not base64!" },
            { bridge: 1, type: "post", id, fromChain: chain, seq: 7, body: "AD4", proof: null },
            { bridge: 1, type: "post", id, fromChain: chain, seq: "-1", body: "AD4", proof: null },
            { bridge: 1, type: "post", id, fromChain: chain, seq: "7", body: "AD4" },
            { bridge: 1, type: "post", id, fromChain: chain, seq: "7", body: "AD4", proof: 3 },
        ]) {
            expect(readMessage(bad), JSON.stringify(bad)).toBeNull();
        }
    });

    it("makes ids the other side reads", () => {
        const made = newId();
        expect(made).toMatch(/^[0-9a-f]{24}$/);
        expect(readMessage({ bridge: 1, type: "heard", id: made })).not.toBeNull();
        expect(newId()).not.toBe(made);
    });
});

describe("a receiver at a provider", () => {
    it("takes an account and a host's name", () => {
        expect(receiverAt("9bob@chainb.example")).toEqual({ receiver: "9bob", provider: "chainb.example" });
        expect(receiverAt("bob@chainb.example")).toEqual({ receiver: "bob", provider: "chainb.example" });
        expect(receiverAt("  Bob @ ChainB.Example:8443 ")).toEqual({ receiver: "bob", provider: "chainb.example:8443" });
    });

    it("takes nothing else", () => {
        for (const bad of ["bob", "bob@", "@chainb.example", "bob@chain b", "bob@https://chainb.example", "bob@chainb.example/x", "bob@a@b", "a".repeat(25) + "@chainb.example", "bob@chainb..example", "bob@.example"]) {
            expect(receiverAt(bad), bad).toBeNull();
        }
        expect(providerOf("chainb.example")).toBe("chainb.example");
        expect(providerOf("chainb.example:99999")).toBe("chainb.example:99999");
        expect(providerOf("chainb.example:")).toBeNull();
    });

    it("knows the bridge's site of a provider, and a provider from a bridge's site only", () => {
        expect(bridgeOrigin("chainb.example:8443")).toBe("https://bridge.chainb.example:8443");
        expect(checkAddress("chainb.example")).toBe("https://bridge.chainb.example/check.html");
        expect(providerOfSite("https://bridge.chaina.example:8835")).toBe("chaina.example:8835");
        for (const other of ["http://bridge.chaina.example", "https://tokens.chaina.example", "https://chaina.example", "https://bridge.chaina.example/path", "https://evil.example/https://bridge.chaina.example"]) {
            expect(providerOfSite(other), other).toBeNull();
        }
    });

    it("lets exactly one origin of another network ask the check window: its home page; that network's bridge host is refused", () => {
        // (An app is used in Home, never at its own address: a window at the other network's bridge host is not the bridge.)
        expect(askerOfSite("https://bridge.open.localhost:8841")).toBeNull();
        expect(askerOfSite("https://home.open.localhost:8841")).toEqual({ network: "open.localhost:8841", through: "home" });
        for (const other of ["https://tokens.open.localhost", "http://bridge.open.localhost", "https://bridge.", "https://homes.open.localhost", "https://open.localhost", "null", ""]) expect(askerOfSite(other), other).toBeNull();
    });
    it("reads the dock's own first message, which names the app that asks, and nothing shaped otherwise", () => {
        expect(dockFrom({ dock: 1, type: "from", app: "bridge" })).toBe("bridge");
        for (const other of [{ dock: 1, type: "from" }, { dock: 1, type: "from", app: "Bridge" }, { dock: 1, type: "from", app: "bridge", more: 1 }, { dock: 2, type: "from", app: "bridge" }, { bridge: 1, type: "from", app: "bridge" }, "from", null]) expect(dockFrom(other)).toBeNull();
    });
});
