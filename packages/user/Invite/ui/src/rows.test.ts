import { describe, expect, it } from "vitest";

import { FAVOR_AT_ACCEPT, type Invite, cleanWhom, contactAddress, rowOf } from "./rows";

const day = () => "17 December";
const invite = (over: Partial<Invite>): Invite => ({ id: 7, address: "7", fuel: "100", gift: "100", label: "PSI", favor: "0", favor_symbol: "", state: "open", account: "", expires: 1, reclaimable: false, secret: "s", whom: "", in_contacts: false, ...over });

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
        expect(row.about).toBe("100 PSI fuel · 100 PSI gift. Good until 17 December");
        expect([row.contact, row.labels, row.link, row.cancel, row.takeBack]).toEqual(["", "Edit label", true, true, false]);
    });
    it("an accepted invite with a label says who they are now, and offers Add to contacts", () => {
        const row = rowOf(invite({ whom: "Mom", state: "used", account: "newaccount", favor: "200", favor_symbol: "PSI", secret: "" }), day);
        expect(row.title).toBe("Mom is @newaccount");
        expect(row.about).toBe("100 PSI fuel · 100 PSI gift. A favor of 200 PSI is on record.");
        expect([row.contact, row.labels, row.link, row.cancel, row.takeBack]).toEqual(["add", "Edit label", false, false, false]);
    });
    it("once Contacts said they are a contact, the row says In contacts instead", () => {
        expect(rowOf(invite({ whom: "Mom", state: "used", account: "newaccount", in_contacts: true }), day).contact).toBe("known");
        expect(rowOf(invite({ state: "used", account: "newaccount", in_contacts: true }), day).contact).toBe("known");
    });
    it("an invite with no label here (made on another device, or none given) reads as before, and a label can be added", () => {
        const open = rowOf(invite({ secret: "" }), day);
        expect(open.title).toBe("100 PSI fuel · 100 PSI gift");
        expect(open.about).toBe("Good until 17 December. Its link was made on another device.");
        expect([open.labels, open.link, open.cancel]).toEqual(["Add a label", false, true]);
        const used = rowOf(invite({ state: "used", account: "newaccount", favor: "200", favor_symbol: "PSI" }), day);
        expect(used.title).toBe("100 PSI fuel · 100 PSI gift");
        expect(used.about).toBe("Made @newaccount. A favor of 200 PSI is on record.");
        expect(used.contact).toBe("add");
    });
    it("an invite that ran out keeps its label and has nobody to add, taken back or not", () => {
        const waiting = rowOf(invite({ whom: "Mom", state: "expired", reclaimable: true, secret: "" }), day);
        expect(waiting.title).toBe("For Mom · ran out unused");
        expect(waiting.about).toBe("100 PSI fuel · 100 PSI gift. Ran out unused. Its fuel and gift can be taken back.");
        expect([waiting.contact, waiting.labels, waiting.cancel, waiting.takeBack]).toEqual(["", "Edit label", false, true]);
        const back = rowOf(invite({ whom: "Mom", state: "expired", secret: "" }), day);
        expect(back.about).toBe("100 PSI fuel · 100 PSI gift. Ran out unused. Its fuel and gift were taken back.");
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
