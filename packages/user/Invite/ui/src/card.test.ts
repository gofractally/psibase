import { describe, expect, it } from "vitest";

import { type Served, cardOf } from "./card";

const LINK = "https://invite.psibase.io:8443/i/8f3k2a#Zq7mXw0aB3cD9eF1gH2iJ4";
const served: Served = {
    title: "@sam42 invited you to psibase.io",
    description: "Your account on psibase.io comes with 100 psi fuel to get started and 100 psi as a welcome gift. Choose a name and make a passkey.",
    picture: "/i/8f3k2a.png?v=0123456789abcdef",
    width: 1200,
    height: 630,
};

describe("the card of an invite's link", () => {
    it("says the title and the description exactly as the link's own page does", () => {
        const card = cardOf(served, LINK);
        expect(card.title).toBe(served.title);
        expect(card.description).toBe(served.description);
        // (Words with marks in them are not rewritten either.)
        const odd = cardOf({ ...served, title: 'An invitation to <a&b> "x"', description: "  two  spaces. " }, LINK);
        expect(odd.title).toBe('An invitation to <a&b> "x"');
        expect(odd.description).toBe("  two  spaces. ");
    });

    it("takes the picture from the link's own address, and names the link's host", () => {
        const card = cardOf(served, LINK);
        expect(card.picture).toBe("https://invite.psibase.io:8443/i/8f3k2a.png?v=0123456789abcdef");
        expect(new URL(card.picture).origin).toBe(new URL(LINK).origin);
        expect(card.host).toBe("invite.psibase.io:8443");
        // The link's secret is in no address that is asked for.
        expect(card.picture).not.toContain("Zq7mXw0aB3cD9eF1gH2iJ4");
        expect(card.shape).toBe("1200 / 630");
        expect(cardOf({ ...served, width: 800, height: 800 }, LINK).shape).toBe("800 / 800");
        expect(cardOf({ ...served, width: 0, height: -1 }, LINK).shape).toBe("1200 / 630");
    });

    it("shows no picture that is not at the link's own host", () => {
        for (const picture of ["", "https://elsewhere.example/i/8f3k2a.png", "//elsewhere.example/i/8f3k2a.png", "/\\elsewhere.example/x.png", "http://invite.psibase.io:8443/i/8f3k2a.png", "https://invite.psibase.io/i/8f3k2a.png", "https://[", "javascript:alert(1)", "data:image/png;base64,AAAA"]) {
            expect(cardOf({ ...served, picture }, LINK).picture, picture).toBe("");
        }
        // The words are still there.
        expect(cardOf({ ...served, picture: "" }, LINK).title).toBe(served.title);
    });
});
