import { describe, expect, it } from "vitest";

import { appCalled, appLink, bridgeSendLink, elsewhere, isHere, rootHost, thisApp } from "./host";

const HERE = "https://tokens.open.localhost:8851/send";

describe("where the wallet's page runs", () => {
    it("knows its app and its network from its host", () => {
        expect(thisApp("tokens.open.localhost")).toBe("tokens");
        expect(rootHost("tokens.open.localhost:8851")).toBe("open.localhost:8851");
    });
    it("reaches another app of this network by a plain link", () => {
        expect(appLink("bridge", "/", HERE)).toBe("https://bridge.open.localhost:8851/");
        expect(appLink("exchange", "/buy?x=1", HERE)).toBe("https://exchange.open.localhost:8851/buy?x=1");
    });
    it("names the Files app by its name, not by its account", () => {
        expect(appCalled("ipfs")).toBe("Files");
        expect(appCalled("exchange")).toBe("@exchange");
    });
});

describe("a receiver on another network", () => {
    it("is a name, an @ and a network", () => {
        expect(elsewhere("bob@closed.localhost")).toEqual({ name: "bob", network: "closed.localhost" });
        expect(elsewhere(" Bob@Closed.Localhost ")).toEqual({ name: "bob", network: "closed.localhost" });
        expect(elsewhere("bob@closed.localhost:8852")).toEqual({ name: "bob", network: "closed.localhost:8852" });
        expect(elsewhere("bob@psibase.io")).toEqual({ name: "bob", network: "psibase.io" });
    });
    it("is nothing else", () => {
        for (const text of ["bob", "", "@closed.localhost", "bob@", "bob@@closed", "bob@closed/..", "bob@-x", "bob smith@closed", "bob@closed.localhost/path", "bob@a b"])
            expect(elsewhere(text), text).toBeNull();
    });
    it("on this very network is just the account", () => {
        expect(isHere("open.localhost", "open.localhost:8851")).toBe(true);
        expect(isHere("open.localhost:8851", "open.localhost:8851")).toBe(true);
        expect(isHere("closed.localhost", "open.localhost:8851")).toBe(false);
    });
    it("is handed to the bridge with what was typed: who, which token, how much", () => {
        const link = new URL(bridgeSendLink({ name: "bob", network: "closed.localhost" }, 3, "10.0000", HERE));
        expect(link.origin).toBe("https://bridge.open.localhost:8851");
        expect(link.pathname).toBe("/");
        expect(Object.fromEntries(link.searchParams)).toEqual({ to: "bob@closed.localhost", token: "3", amount: "10.0000" });
    });
});
