import { describe, expect, it } from "vitest";

import { cleanWhom, contactAddress, FAVOR_AT_ACCEPT, giveRows, hasFavor, headOf, hostGives, hostNameOf, outOfFuel, rowOf, type Invite } from "./rows";

const day = () => "17 December";
const invite = (over: Partial<Invite>): Invite => ({ id: 7, address: "7", fuel: "100", gift: "100", label: "psi", favor: "0", favor_symbol: "", state: "open", account: "", expires: 1, reclaimable: false, secret: "s", whom: "", in_contacts: false, ...over });

describe("a label", () => {
    it("is one short line, without the spaces around it", () => {
        expect(cleanWhom("  Mom ")).toBe("Mom");
        expect(cleanWhom("Sam from work")).toBe("Sam from work");
        expect(cleanWhom("")).toBe("");
        expect(cleanWhom("é".repeat(40))).toBe("é".repeat(40));
        expect(cleanWhom("a".repeat(41))).toBeUndefined();
        expect(cleanWhom("two\nlines")).toBeUndefined();
    });
});

describe("a row of the list", () => {
    it("a waiting invite with a label says who it is for", () => {
        const row = rowOf(invite({ whom: "Mom" }), day);
        expect(row.title).toBe("For Mom · waiting");
        expect(row.about).toBe("100 psi fuel · 100 psi gift. Good until 17 December");
        expect([row.contact, row.labels, row.link, row.cancel, row.takeBack]).toEqual(["", "Edit label", true, true, false]);
    });
    it("an accepted invite with a label says who they are now, and offers Add to contacts", () => {
        const row = rowOf(invite({ whom: "Mom", state: "used", account: "newaccount", favor: "200.00", favor_symbol: "PSI", secret: "" }), day);
        expect(row.title).toBe("Mom is @newaccount");
        expect(row.about).toBe("100 psi fuel · 100 psi gift. A favor of 200.00 PSI is on record.");
        expect([row.contact, row.labels, row.link, row.cancel, row.takeBack]).toEqual(["add", "Edit label", false, false, false]);
    });
    it("once Contacts said they are a contact, the row says In contacts instead", () => {
        expect(rowOf(invite({ whom: "Mom", state: "used", account: "newaccount", in_contacts: true }), day).contact).toBe("known");
        expect(rowOf(invite({ state: "used", account: "newaccount", in_contacts: true }), day).contact).toBe("known");
    });
    it("an invite with no label here (made on another device, or none given) reads as before, and a label can be added", () => {
        const open = rowOf(invite({ secret: "" }), day);
        expect(open.title).toBe("100 psi fuel · 100 psi gift");
        expect(open.about).toBe("Good until 17 December. Its link was made on another device.");
        expect([open.labels, open.link, open.cancel]).toEqual(["Add a label", false, true]);
        const used = rowOf(invite({ state: "used", account: "newaccount", favor: "200.00", favor_symbol: "PSI" }), day);
        expect(used.title).toBe("100 psi fuel · 100 psi gift");
        expect(used.about).toBe("Made @newaccount. A favor of 200.00 PSI is on record.");
        expect(used.contact).toBe("add");
    });
    it("an invite that ran out keeps its label and has nobody to add, taken back or not", () => {
        const waiting = rowOf(invite({ whom: "Mom", state: "expired", reclaimable: true, secret: "" }), day);
        expect(waiting.title).toBe("For Mom · ran out unused");
        expect(waiting.about).toBe("100 psi fuel · 100 psi gift. Ran out unused. Its fuel and gift can be taken back.");
        expect([waiting.contact, waiting.labels, waiting.cancel, waiting.takeBack]).toEqual(["", "Edit label", false, true]);
        const back = rowOf(invite({ whom: "Mom", state: "expired", secret: "" }), day);
        expect(back.about).toBe("100 psi fuel · 100 psi gift. Ran out unused. Its fuel and gift were taken back.");
        expect([back.contact, back.takeBack]).toEqual(["", false]);
    });
    it("a cancelled invite has no label to show or to add", () => {
        const row = rowOf(invite({ state: "cancelled", secret: "" }), day);
        expect(row.about).toBe("Cancelled. Its fuel and gift went back to your invite deposit.");
        expect([row.contact, row.labels, row.link, row.cancel, row.takeBack]).toEqual(["", "", false, false, false]);
    });
    it("never speaks of a favor as something owed", () => {
        for (const state of ["open", "used", "expired", "cancelled"])
            for (const whom of ["", "Mom"]) {
                const row = rowOf(invite({ state, whom, account: state === "used" ? "x" : "", favor: "1", favor_symbol: "PSI" }), day);
                expect(`${row.title} ${row.about}`).not.toMatch(/\b(debt|owe[sd]?|iou|credit)\b/i);
            }
    });
});

describe("the acceptance page's line under the inviter's favor", () => {
    it("never speaks of a favor as something owed, not even to deny it; it says good will, which binds nobody and should balance out", () => {
        expect(FAVOR_AT_ACCEPT).not.toMatch(/\b(debt|owe[sd]?|iou|credit|repay\w*|return it)\b/i);
        expect(FAVOR_AT_ACCEPT).toMatch(/good will/);
        expect(FAVOR_AT_ACCEPT).toMatch(/binds nobody/);
    });
});

describe("In contacts", () => {
    it("leads to that contact in the Contacts app of this network", () => {
        expect(contactAddress("newaccount", { protocol: "https:", host: "invite.example.net:8443" })).toBe("https://contacts.example.net:8443/?contact=newaccount");
    });
});

describe("the acceptance page of a HOST's invite (a network's own sign-up made it)", () => {
    const record = { inviter: "signupsvc", fuel: "10.25 psi", gift: "100 psi", favor: "0.00 PSI" };
    it("names the host as the visitor's address shows it, the port left out", () => {
        expect(hostNameOf("invite.example.net")).toBe("example.net");
        expect(hostNameOf("invite.example.net:8443")).toBe("example.net");
        expect(hostNameOf("invite.psibase.localhost:8180")).toBe("psibase.localhost");
    });
    it("says what it gives in one sentence, with the record's amounts and the host's name", () => {
        expect(hostGives("example.net", "100 psi", "10.25 psi")).toBe("A welcome gift from example.net: 100 psi, and 10.25 psi of fuel to get started.");
        expect(hostGives("example.net", "100 psi", "")).toBe("A welcome gift from example.net: 100 psi.");
        expect(hostGives("example.net", "", "10.25 psi")).toBe("From example.net: 10.25 psi of fuel to get started.");
        expect(hostGives("example.net", "", "")).toBe("");
    });
    it("names no account and speaks of no favor: no @, no favor row, no favor sentence", () => {
        const said = [
            headOf(true, record.inviter, "open", "has invited you to example", "example"),
            headOf(true, record.inviter, "used", "invited you", "example"),
        ];
        expect(said).toEqual([
            { account: "", words: "Welcome to example" },
            { account: "", words: "An invitation to example" },
        ]);
        expect(giveRows(true, record)).toEqual([]);
        const everything = JSON.stringify([said, giveRows(true, record), hostGives("example.net", record.gift, record.fuel)]);
        expect(everything).not.toMatch(/@|favor|signupsvc/i);
    });
});

describe("the acceptance page of a PERSON's invite", () => {
    // The record as the invite's own document gives it: the favor written by Favor's rule, the token's amounts as before.
    const record = { inviter: "dan", fuel: "100 psi", gift: "100 psi", favor: "200.00 PSI" };
    it("is led by the inviter's @name, and lists the fuel, the gift and the favor from them", () => {
        expect(headOf(false, "dan", "open", "has invited you to example", "example")).toEqual({ account: "dan", words: "has invited you to example" });
        expect(giveRows(false, record)).toEqual([
            { name: "Fuel to get started", note: "", amount: "100 psi" },
            { name: "Welcome gift", note: "", amount: "100 psi" },
            { name: "Favor from @dan", note: FAVOR_AT_ACCEPT, amount: "200.00 PSI" },
        ]);
    });
    it("an invite nobody has a record of names nobody", () => {
        expect(headOf(false, "", "unknown", "No such invitation", "example")).toEqual({ account: "", words: "No such invitation" });
        expect(headOf(true, "dan", "unknown", "No such invitation", "example")).toEqual({ account: "", words: "No such invitation" });
    });
});

describe("the list of one's own invites", () => {
    it("says a favor is on record only where one is: a host's invite records none", () => {
        // The favor as the plugin writes it, by Favor's rule: "200.00" of PSI, and nothing of it "0.00" ("0" of a unit of no places).
        expect(hasFavor("200.00")).toBe(true);
        expect(hasFavor("0.00")).toBe(false);
        expect(hasFavor("0")).toBe(false);
        const used = rowOf(invite({ state: "used", account: "newaccount", favor: "0.00", favor_symbol: "PSI", secret: "" }), day);
        expect(used.about).toBe("Made @newaccount.");
        expect(used.about).not.toMatch(/favor/i);
        // Shown as it was written: its two places are not cut here.
        expect(rowOf(invite({ state: "used", account: "newaccount", favor: "200.00", favor_symbol: "PSI", secret: "" }), day).about).toBe("Made @newaccount. A favor of 200.00 PSI is on record.");
    });
});

describe("the refusal when an invitation's fuel did not cover the account", () => {
    it("names the person to ask for a person's invite, and for a HOST's names nobody and asks nobody: the sign-up is started again", () => {
        const person = outOfFuel(false, "dan");
        expect(person).toContain("Ask @dan for a new invitation.");
        const host = outOfFuel(true, "signupsvc");
        expect(host).toBe("The account was not created: the fuel that comes with this sign-up did not cover the cost. Start the sign-up again.");
        expect(host).not.toMatch(/@|invited|Ask /);
        // (A person's invite whose maker is not known still has somebody to ask.)
        expect(outOfFuel(false, "")).toContain("Ask whoever invited you for a new invitation.");
    });
});
