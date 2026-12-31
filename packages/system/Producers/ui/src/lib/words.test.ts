// @vitest-environment happy-dom
import { describe, expect, it } from "vitest";

import { OUTCOME } from "./plugin";
import { accountOf, atLeast, fingerprint, lasting, nameOf, nothingChanged, outcomeWords, placeOf, refusalWords, sameBytes, sizeOf, snapshotWords, versionOf, when, why } from "./words";

const id = (...first: number[]) => Uint8Array.from({ length: 32 }, (_, at) => first[at] ?? 0);

describe("a key's twelve signs", () => {
    it("are the ones the service's own test gives for the same ids", () => {
        expect(fingerprint(id(0x00, 0x44, 0x32, 0x14, 0xc7, 0x42, 0x54, 0xbf))).toBe("0123-4567-89AB");
        expect(fingerprint(id(0x63, 0x5c, 0xf8, 0x46, 0x53, 0xa5, 0x6d, 0x70))).toBe("CDEF-GHJK-MNPQ");
        expect(fingerprint(id(0xa5, 0x6d, 0x7c, 0x67, 0x5b, 0xe7, 0x7d, 0xf0))).toBe("MNPQ-RSTV-WXYZ");
        expect(fingerprint(id())).toBe("0000-0000-0000");
        expect(fingerprint(id(0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff))).toBe("ZZZZ-ZZZZ-ZZZZ");
    });

    it("show the first 60 bits and nothing after them", () => {
        expect(fingerprint(id(0, 0, 0, 0, 0, 0, 0, 0x0f))).toBe("0000-0000-0000");
        expect(fingerprint(id(0, 0, 0, 0, 0, 0, 0, 0x10))).toBe("0000-0000-0001");
        expect(fingerprint(id(0, 0, 0, 0, 0, 0, 0, 0, 0xff))).toBe("0000-0000-0000");
    });

    it("are never hex, and an id too short for them has none", () => {
        const all = fingerprint(Uint8Array.from({ length: 32 }, (_, at) => (at * 37 + 11) & 255));
        expect(all).toMatch(/^[0-9A-HJKMNP-TV-Z]{4}-[0-9A-HJKMNP-TV-Z]{4}-[0-9A-HJKMNP-TV-Z]{4}$/);
        expect(fingerprint(new Uint8Array(7))).toBe("");
    });

    it("name a release's place in an address without the dashes", () => {
        expect(placeOf(id(0x63, 0x5c, 0xf8, 0x46, 0x53, 0xa5, 0x6d, 0x70))).toBe("CDEFGHJKMNPQ");
    });
});

describe("an account", () => {
    it("goes from its name to its number and back", () => {
        const alice = accountOf(" alice ");
        expect(alice).not.toBeNull();
        expect(typeof alice!.value).toBe("bigint");
        expect(nameOf(alice!)).toBe("alice");
    });

    it("is none where the text is no account's name", () => {
        expect(accountOf("")).toBeNull();
        expect(accountOf("Not A Name")).toBeNull();
    });
});

describe("a time the chain said", () => {
    it("reads the same for everybody, in UTC", () => {
        expect(when(1798650300)).toBe("30 Dec 2026, 17:05 UTC");
        expect(when(0)).toBe("1 Jan 1970, 00:00 UTC");
    });

    it("has its length in the largest whole unit", () => {
        expect(lasting(86400)).toBe("24 hours");
        expect(lasting(7 * 86400)).toBe("7 days");
        expect(lasting(3600)).toBe("1 hour");
        expect(lasting(6 * 3600)).toBe("6 hours");
        expect(lasting(90)).toBe("90 seconds");
        expect(snapshotWords(0)).toBe("No snapshots");
        expect(snapshotWords(43200)).toBe("A snapshot every 12 hours");
    });
});

describe("a size and a version", () => {
    it("are written whole", () => {
        expect(sizeOf(1048576)).toBe("1 MB");
        expect(sizeOf(65536)).toBe("64 KB");
        expect(sizeOf(1500)).toBe("1,500 bytes");
        expect(versionOf([0, 30, 1])).toBe("0.30.1");
        expect(versionOf([0, 0, 0])).toBe("");
        expect(versionOf(null)).toBe("");
    });

    it("compare by their parts in order", () => {
        expect(atLeast([0, 30, 1], [0, 30, 1])).toBe(true);
        expect(atLeast([0, 31, 0], [0, 30, 9])).toBe(true);
        expect(atLeast([0, 30, 0], [0, 30, 1])).toBe(false);
        expect(atLeast([1, 0, 0], [0, 99, 99])).toBe(true);
    });
});

describe("how a decision ended and why a send failed", () => {
    it("has a word for each outcome, and no number for one it does not know", () => {
        expect([OUTCOME.APPLIED, OUTCOME.REFUSED, OUTCOME.EXPIRED, OUTCOME.WITHDRAWN, OUTCOME.VOID].map(outcomeWords)).toEqual(["made", "refused", "ran out of time", "taken back", "no longer possible"]);
        expect(outcomeWords(9)).toBe("ended");
    });

    it("knows nothing was changed after a refusal", () => {
        expect(nothingChanged(Object.assign(new Error("no"), { source: "plugin" }))).toBe(true);
        expect(nothingChanged(Object.assign(new Error("chain: no"), { source: "plugin" }))).toBe(true);
        expect(nothingChanged(Object.assign(new Error("no"), { source: "host", code: "refused" }))).toBe(true);
        expect(nothingChanged(undefined)).toBe(true);
    });

    it("does not know what was changed after a timeout, an ended session or a plugin that stopped, whoever says so", () => {
        expect(nothingChanged(Object.assign(new Error("late"), { source: "host", code: "timeout" }))).toBe(false);
        expect(nothingChanged(Object.assign(new Error("unknown-outcome: the page that was signing this closed"), { source: "plugin", code: "timeout" }))).toBe(false);
        expect(nothingChanged(Object.assign(new Error("timed out"), { source: "plugin" }))).toBe(false);
        expect(nothingChanged(Object.assign(new Error("gone"), { source: "host", code: "session-ended" }))).toBe(false);
        expect(nothingChanged(Object.assign(new Error("it stopped"), { source: "host", code: "unavailable" }))).toBe(false);
    });

    it("says a failure as a sentence without its full stop, and a refused read without its first words", () => {
        expect(why(new Error("the release is no longer named."))).toBe("the release is no longer named");
        expect(why(undefined)).toBe("that did not work");
        expect(refusalWords("not authorized: for the producers")).toBe("for the producers");
    });

    it("says a failure without the word that names its kind, and keeps a sentence's own colon", () => {
        expect(why(Object.assign(new Error("chain: bob is not a producer"), { source: "plugin" }))).toBe("bob is not a producer");
        expect(why(Object.assign(new Error("not-signed-in: sign in first"), { source: "plugin" }))).toBe("sign in first");
        expect(why(new Error("this is not the text a node gives for a key: it names an account, a key and a proof"))).toBe("this is not the text a node gives for a key: it names an account, a key and a proof");
        expect(refusalWords("lost: the connection to the node was lost")).toBe("the connection to the node was lost");
    });

    it("never says what the host says of a method or its arguments", () => {
        expect(why(Object.assign(new Error("no such method: propose_account"), { source: "host", code: "no-method" }))).toBe("this page and the app do not fit together; load the page again");
        expect(why(Object.assign(new Error("propose_number: `kind` is not a number"), { source: "host", code: "bad-arguments" }))).toBe("this page and the app do not fit together; load the page again");
    });

    it("tells the same bytes from other bytes", () => {
        expect(sameBytes(id(1, 2), id(1, 2))).toBe(true);
        expect(sameBytes(id(1, 2), id(1, 3))).toBe(false);
        expect(sameBytes(id(1), new Uint8Array(31))).toBe(false);
    });
});
