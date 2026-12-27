import { describe, expect, it } from "vitest";

import { access, backgroundApps, consent, decide, defaults, grant, never, status, type Privacy } from "./peer-privacy";
import { decode, encode } from "./peer-preferences";

describe("Home privacy", () => {
    it("starts private, distinguishes the user's own devices, and never opts an app in", () => {
        const rules = defaults();
        expect(backgroundApps(rules, ["mail"])).toEqual([]);
        expect(status(rules, "mail")).toBe("ask");
        expect(access(rules, "mail", "bob", false)).toEqual(never);
        expect(access(rules, "mail", "alice", true)).toEqual({ receive: true, presence: "online", receipts: false, notify: true });
        expect(access(rules, "mail", "self", false, true).receive).toBe(true);
        expect(access(rules, "mail", "self", false, true).notify).toBe(false);
    });

    it("shows an app's own explanation and keeps refusals until the person changes them", () => {
        const rules = defaults();
        const why = "Receive new messages while Home is open.";
        expect(consent(rules, "mail", why)).toBe("prompt");
        expect(consent(rules, "mail", "   ")).toBe("unavailable");
        expect(consent(rules, "mail", "a".repeat(161))).toBe("unavailable");
        expect(consent(rules, "mail", "pay\u202eings")).toBe("unavailable");
        decide(rules, "mail", why, "ask");
        expect(consent(rules, "mail", why)).toBe("prompt");
        decide(rules, "mail", why, "denied");
        expect(consent(rules, "mail", "Please ask again")).toBe("denied");
        expect(rules.apps.get("mail")?.reason).toBe(why);
        grant(rules, "mail", true);
        expect(status(rules, "mail")).toBe("allowed");
        expect(backgroundApps(rules, ["mail", "chat"])).toEqual(["mail"]);
        expect(backgroundApps(rules, ["chat"])).toEqual([]);
        expect(consent(rules, "chat", why)).toBe("prompt");
        grant(rules, "mail", false);
        expect(consent(rules, "mail", why)).toBe("denied");
        expect(() => grant(rules, "chat", true)).toThrow();
    });

    it("gives blocks the final word, including for contacts with explicit exceptions", () => {
        const rules = defaults();
        rules.receive = rules.presence = rules.receipts = rules.notify = "everyone";
        rules.people.set("alice", { blocked: true, receive: true, presence: true, receipts: true, notify: true });
        expect(access(rules, "mail", "alice", true)).toEqual(never);
        expect(access(rules, "mail", "bob", false).receipts).toBe(true);
        rules.people.set("alice", { blocked: false, presence: false, receipts: false, notify: false });
        expect(access(rules, "mail", "alice", true)).toEqual({ receive: true, presence: "hidden", receipts: false, notify: false });
        rules.people.set("alice", { blocked: false, receive: false });
        expect(access(rules, "mail", "alice", true)).toEqual(never);
    });

    it("supports one contact as an exception to Nobody and immediate revocation", () => {
        const rules = defaults();
        rules.receive = "nobody";
        rules.away = true;
        rules.people.set("alice", { blocked: false, receive: true, receipts: true });
        expect(access(rules, "mail", "alice", true)).toEqual({ receive: true, presence: "away", receipts: true, notify: true });
        rules.people.delete("alice");
        expect(access(rules, "mail", "alice", true)).toEqual(never);
    });

    it("silences notifications per app and across apps without stopping delivery", () => {
        const rules = defaults();
        decide(rules, "mail", "Receive new mail", "allowed");
        rules.apps.get("mail")!.notify = false;
        expect(access(rules, "mail", "alice", true).notify).toBe(false);
        expect(access(rules, "chat", "alice", true).notify).toBe(true);
        rules.quiet = true;
        expect(access(rules, "chat", "alice", true)).toMatchObject({ notify: false, receive: true });
    });

    it("roundtrips typed policy bytes, rejects invalid or truncated input", () => {
        const rules: Privacy = { ...defaults(), quiet: true, away: true, receipts: "contacts" };
        decide(rules, "mail", "Receive new messages", "denied");
        rules.people.set("alice", { blocked: false, receive: true, notify: false });
        rules.people.set("bob", { blocked: true });
        const bytes = encode(rules);
        expect(decode(bytes)).toEqual(rules);
        expect(() => decode(bytes.subarray(0, Math.floor(bytes.length / 2)))).toThrow();
        rules.people.set("invalid/name", { blocked: true });
        expect(() => encode(rules)).toThrow();
    });
});

it("preserves a separate page opt-in and explicit refusal in typed app permissions", () => {
    const rules = defaults();
    decide(rules, "discuss", "Follow conversations", "allowed");
    decide(rules, "calendar", "Receive alerts", "allowed");
    rules.apps.get("discuss")!.retain = true;
    const enabled = decode(encode(rules));
    expect(enabled.apps.get("discuss")?.retain).toBe(true);
    expect(enabled.apps.get("calendar")?.retain).toBeUndefined();
    grant(enabled, "discuss", false);
    grant(enabled, "discuss", true);
    expect(decode(encode(enabled)).apps.get("discuss")?.retain).toBe(false);
});
