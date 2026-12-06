// The rules of a token's terms page (the page every issuer serves at
// /token/<symbol or number>/terms): its script's own module, as the
// issuers serve it (`../../../terms/assets/terms-logic.js`).
import { describe, expect, it } from "vitest";

import {
    type Facts,
    afterAsking,
    call,
    done,
    returnAddress,
    view,
} from "../../../terms/assets/terms-logic.js";

import { readersOf } from "./readers";

const facts = (over: Partial<Facts> = {}): Facts => ({
    name: "PSI",
    issuer: "genesis",
    cancelled: false,
    approves: false,
    user: "alice",
    standing: "none",
    ...over,
});

describe("what a token's terms page shows", () => {
    it("says nothing of the reader until the node has said who is signed in", () => {
        const v = view(facts({ user: undefined, standing: null }));
        expect(v).toEqual({ status: "", accept: null, reject: null, signIn: false, check: false });
    });

    it("offers a visitor who is not signed in the way to sign in, and no choice", () => {
        const v = view(facts({ user: null, standing: null }));
        expect(v.signIn).toBe(true);
        expect(v.accept).toBeNull();
        expect(v.reject).toBeNull();
        expect(v.status).toContain("You are not signed in");
    });

    it("offers both buttons before the wallet was asked, says that it was not, and offers to ask", () => {
        const v = view(facts({ standing: null }));
        expect(v.accept?.does).toBe("accept");
        expect(v.reject?.does).toBe("decline");
        expect(v.check).toBe(true);
        expect(v.status).toContain("Signed in as alice");
        expect(v.status).toContain("has not asked your wallet");
    });

    it("offers an account that has not accepted the token Accept and Reject", () => {
        const v = view(facts());
        expect(v.status).toBe("alice has not accepted PSI.");
        expect(v.accept?.does).toBe("accept");
        expect(v.accept?.says).toContain("It is not undone");
        expect(v.reject?.does).toBe("decline");
        expect(v.check).toBe(false);
        expect(v.signIn).toBe(false);
    });

    it("says that the issuer is asked, where the issuer chooses its holders", () => {
        const v = view(facts({ approves: true, issuer: "t2-approve", name: "Token #7" }));
        expect(v.status).toContain("t2-approve chooses who may hold it");
        expect(v.accept?.does).toBe("accept");
    });

    it("tells an account that has accepted so, and offers the other choice: to refuse it from now on", () => {
        const v = view(facts({ standing: "accepted" }));
        expect(v.status).toBe("alice has accepted PSI.");
        expect(v.accept).toBeNull();
        expect(v.reject?.does).toBe("refuse");
        expect(v.reject?.says).toContain("You keep what you hold");
    });

    it("tells an account that refuses the token so, and offers the other choice: to take it again", () => {
        const v = view(facts({ standing: "rejected" }));
        expect(v.status).toContain("now refuses it");
        expect(v.reject).toBeNull();
        expect(v.accept?.does).toBe("allow");
    });

    it("offers nothing of a cancelled token, to anybody", () => {
        for (const user of ["alice", null, undefined]) {
            const v = view(facts({ cancelled: true, user, standing: null }));
            expect(v.accept).toBeNull();
            expect(v.reject).toBeNull();
            expect(v.signIn).toBe(false);
            expect(v.status).toContain("genesis has cancelled PSI");
        }
    });
});

describe("what a button of the terms page does", () => {
    it("is one call of the tokens2 plugin, or nothing at all for an account that has not accepted and rejects", () => {
        expect(call("accept", 7)).toEqual({ intf: "settings", method: "acceptToken", params: [7] });
        expect(call("refuse", 7)).toEqual({ intf: "settings", method: "setTokenState", params: [7, "reject"] });
        expect(call("allow", 7)).toEqual({ intf: "settings", method: "setTokenState", params: [7, "ask"] });
        // Nothing records an account's own refusal before it accepts.
        expect(call("decline", 7)).toBeNull();
        expect(done("decline", facts())).toContain("Nothing was sent");
        expect(done("decline", facts())).toContain("keeps no record of a refusal");
        expect(done("accept", facts())).toBe("You accepted PSI.");
        expect(done("refuse", facts())).toBe("You refuse PSI from now on.");
        expect(done("allow", facts())).toBe("PSI can be sent to you again.");
    });

    it("goes on after the wallet was asked only where the button still means what it said", () => {
        // Pressed before the wallet was asked; it answers "none": go on.
        expect(afterAsking("accept", view(facts()))?.does).toBe("accept");
        expect(afterAsking("reject", view(facts()))?.does).toBe("decline");
        // It answers "accepted": Reject would now refuse the token from
        // now on, which is not what the button said. Shown, not done.
        expect(afterAsking("reject", view(facts({ standing: "accepted" })))).toBeNull();
        expect(afterAsking("accept", view(facts({ standing: "accepted" })))).toBeNull();
        // It answers "rejected": Accept would now take the token again.
        expect(afterAsking("accept", view(facts({ standing: "rejected" })))).toBeNull();
        expect(afterAsking("reject", view(facts({ standing: "rejected" })))).toBeNull();
    });
});

describe("the return address of the terms page", () => {
    const HERE = "https://genesis.psibase.localhost:8080/token/psi/terms?return=x";
    it("is shown for an https address of an app's host on this network", () => {
        expect(returnAddress("https://exchange.psibase.localhost:8080/markets?pair=1#top", HERE)).toBe(
            "https://exchange.psibase.localhost:8080/markets?pair=1#top",
        );
        expect(returnAddress("https://exchange.example.org/", "https://genesis.example.org/token/1/terms")).toBe(
            "https://exchange.example.org/",
        );
    });

    it("is not shown for anything else", () => {
        for (const bad of [
            null,
            "",
            "/markets",
            "exchange.psibase.localhost:8080",
            // Another scheme, another network, another port.
            "http://exchange.psibase.localhost:8080/",
            "javascript:alert(1)",
            "data:text/html,x",
            "https://exchange.example.org/",
            "https://exchange.psibase.localhost/",
            "https://exchange.psibase.localhost:9090/",
            // A host that only ends like this network's, or is under an app's.
            "https://evilpsibase.localhost:8080/",
            "https://a.exchange.psibase.localhost:8080/",
            "https://psibase.localhost:8080/",
            "https://exchange.psibase.localhost:8080.evil.org/",
            // A user in the address, which a browser shows as if it were the host.
            "https://genesis.psibase.localhost:8080@evil.org/",
            "https://user:pw@exchange.psibase.localhost:8080/",
            // One of the node's own hosts is no app's.
            "https://x-admin.psibase.localhost:8080/",
            `https://exchange.psibase.localhost:8080/${"a".repeat(2100)}`,
        ])
            expect(returnAddress(bad, HERE), String(bad)).toBeNull();
        // And never on a page whose own host has no network part.
        expect(returnAddress("https://exchange.localhost/", "https://localhost/token/1/terms")).toBeNull();
    });
});

describe("the apps that can read the user's balances", () => {
    it("are the rows the wallet's plugin answers, each with what the user said", () => {
        expect(
            readersOf({
                edges: [
                    { node: { app: "exchange", allowed: true }, cursor: "0" },
                    { node: { app: "shop", allowed: false }, cursor: "1" },
                ],
                pageInfo: {},
            }),
        ).toEqual([
            { app: "exchange", allowed: true },
            { app: "shop", allowed: false },
        ]);
        expect(readersOf({ edges: [] })).toEqual([]);
        expect(() => readersOf({ nope: 1 })).toThrow();
    });
});
