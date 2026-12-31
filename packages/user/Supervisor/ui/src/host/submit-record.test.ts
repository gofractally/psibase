// @vitest-environment node
// THE PACKED RECORDS BETWEEN THE BROKER AND THIS HOST, held to the crates' own cases:
//   - a transaction as the broker hands it out, read by this host's one reader of it (transaction.ts `callOf`):
//     rust/psibase_broker/tests/data/packed-submits.json, section `calls`, each of which names its send in the
//     section `submits`;
//   - the list of an app's verify services as this host hands it to the broker (`packVerifiers`): the same file,
//     section `verifiers`;
//   - what became of a transaction as this host hands it to the broker (`packApplied`):
//     rust/psibase_client_plugin/tests/data/packed-actions.json, section `applied`.
// The crates' own tests write those files and hold them to the Rust records. The files are read, not copied. In
// them a number is decimal digits in a string and bytes are hex; a member whose name ends in Text is for a person
// and is not read here. EVERY ROW A SECTION HAS IS WALKED; a case is named where that one case is meant.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import { type WrittenCall, appliedOf, packedCall, verifiersOf } from "../test/handed-out";
import { fromHex, toHex } from "./host";
import { type Applied, type Submit, type SubmitCall, callOf, packApplied, packVerifiers } from "./transaction";

type Send = {
    name: string;
    actions: { service: string; method: string; data: string }[];
    evidence: { verifyService: string; claim: string; proof: string }[] | null;
    evidenceBy: string[] | null;
    own: string[] | null;
    /** The bare send's own bytes: a host is handed none such (a send comes inside its call). */
    packed: string;
};
type Call = {
    name: string;
    from: string;
    app: string;
    origin: string;
    root: string;
    fuel: string;
    ownView: boolean;
    confirm: boolean;
    joined: { service: string; how: string }[];
    /** The NAME of the case of `submits` that is this call's send. */
    submit: string;
    permission: string | null;
    under: string | null;
    packed: string;
};
type Listed = { name: string; list: string[] | null; packed: string };
type Became = { name: string; id: string | null; blockNumber: string | null; blockId: string | null; answers: string[] | null; packed: string };

const ROOT = resolve(import.meta.dirname, "../../../../../..");
const BROKERS = JSON.parse(readFileSync(`${ROOT}/rust/psibase_broker/tests/data/packed-submits.json`, "utf8")) as { submits: Send[]; calls: Call[]; verifiers: Listed[] };
const LIBRARYS = JSON.parse(readFileSync(`${ROOT}/rust/psibase_client_plugin/tests/data/packed-actions.json`, "utf8")) as { applied: Became[] };
const { submits: SENDS, calls: CALLS, verifiers: LISTS } = BROKERS;
const APPLIED = LIBRARYS.applied;
const call = (name: string) => CALLS.find((c) => c.name === name)!;
const packedOf = (name: string) => fromHex(call(name).packed);

/** What a case of `submits` says its record holds: every number whole, `null` where the record has no such member. */
const sent = (s: Send): Submit => ({
    actions: s.actions.map((a) => ({ service: BigInt(a.service), method: BigInt(a.method), data: fromHex(a.data) })),
    evidence: s.evidence && s.evidence.map((piece) => ({ verifyService: BigInt(piece.verifyService), claim: fromHex(piece.claim), proof: fromHex(piece.proof) })),
    evidenceBy: s.evidenceBy && s.evidenceBy.map((app) => BigInt(app)),
    own: s.own && s.own.map((place) => Number(place)),
});
/** What a case of `calls` says its record holds: its own members, and as its send THE STATED MEMBERS OF THE CASE OF `submits` IT NAMES. */
const stated = (c: Call): SubmitCall => ({
    from: BigInt(c.from),
    app: BigInt(c.app),
    origin: BigInt(c.origin),
    root: BigInt(c.root),
    fuel: Number(c.fuel),
    ownView: c.ownView,
    confirm: c.confirm,
    joined: c.joined.map((j) => ({ service: BigInt(j.service), how: Number(j.how) })),
    submit: sent(SENDS.find((s) => s.name === c.submit)!),
    permission: c.permission,
    under: c.under === null ? null : BigInt(c.under),
});

describe("a transaction as the broker hands it out (the host call `submit`), read by the host's one reader of it", () => {
    it("every case of the broker's file reads as the members the file states, each in its place, and its send as the members of the case it names", () => {
        // (The cases this file's other tests name are in what is walked, and each call's send is a case the file has.)
        expect(CALLS.map((c) => c.name)).toEqual(
            expect.arrayContaining([
                "own-send",
                "asked-about",
                "under-a-permission",
                "words-that-cross-nothing",
                "in-the-background",
                "fuel-leads",
                "joined-standing",
                "joined-once-and-none-its-own",
                "a-hashed-apps-own-send",
                "own-not-said",
                "evidence-of-two-apps",
                "evidence-who-not-said",
                "a-numbered-service-and-the-largest-root",
            ]),
        );
        expect(CALLS.filter((c) => !SENDS.some((s) => s.name === c.submit)).map((c) => c.name)).toEqual([]);
        for (const c of CALLS) expect(callOf(fromHex(c.packed)), c.name).toEqual(stated(c));
    });

    it("each member the broker used to hand over beside the call is read from the record: who asked and for whom, the fuel, whether the user is asked, who joined and how, the words, under whom", () => {
        const under = callOf(packedOf("under-a-permission"));
        expect([under.from, under.app, under.origin, under.permission, under.under]).toEqual([2280627857514299392n, 2280627857514299392n, 3028274925220659200n, "shop: a payment of up to 5 a day", 2280627857514299392n]);
        expect([callOf(packedOf("asked-about")).confirm, callOf(packedOf("own-send")).confirm]).toEqual([true, false]);
        expect([callOf(packedOf("own-send")).ownView, callOf(packedOf("asked-about")).ownView]).toEqual([true, false]);
        expect([callOf(packedOf("fuel-leads")).fuel, callOf(packedOf("own-send")).fuel]).toEqual([1, 0]);
        expect([callOf(packedOf("joined-standing")).joined, callOf(packedOf("joined-once-and-none-its-own")).joined, callOf(packedOf("own-send")).joined]).toEqual([
            [{ service: 4644414081539768320n, how: 2 }],
            [{ service: 2280627857514299392n, how: 1 }],
            [],
        ]);
    });

    it("a member the record does not have is not that member, empty", () => {
        expect(callOf(packedOf("own-not-said")).submit).toMatchObject({ evidence: null, evidenceBy: null, own: null });
        expect(callOf(packedOf("joined-once-and-none-its-own")).submit.own).toEqual([]);
        const without = callOf(packedOf("evidence-who-not-said")).submit;
        expect([without.evidence?.length, without.evidenceBy]).toEqual([1, null]);
        // The call's own two: a plain send has neither, a `submit_under` that crosses nothing has the words alone.
        const plain = callOf(packedOf("own-send"));
        expect([plain.permission, plain.under]).toEqual([null, null]);
        const words = callOf(packedOf("words-that-cross-nothing"));
        expect([words.permission, words.under]).toEqual(["mine", null]);
    });

    it("a number is read whole: an app, a service and a method numbered by a hash, an account with a number after its name, and a root of all 64 bits", () => {
        const hashed = callOf(packedOf("a-hashed-apps-own-send"));
        expect([hashed.from, hashed.app, hashed.origin, hashed.submit.actions]).toEqual([
            17047781856039680768n,
            17047781856039680768n,
            17047781856039680768n,
            [{ service: 17047781856039680768n, method: 12260055885296307062n, data: Uint8Array.of(1) }],
        ]);
        const both = callOf(packedOf("evidence-of-two-apps")).submit;
        expect([both.evidence?.[1].verifyService, both.evidenceBy]).toEqual([1168318515686408447n, [91772964424024064n, 1168318515686408192n]]);
        expect(callOf(packedOf("a-numbered-service-and-the-largest-root")).root).toBe(18446744073709551615n);
        expect(callOf(packedOf("in-the-background")).root).toBe(0n);
    });

    it("what is read is the reader's own copy: the bytes written over afterwards change nothing that was read", () => {
        const packed = packedOf("evidence-of-two-apps");
        const read = callOf(packed);
        packed.fill(0xee);
        expect(read).toEqual(stated(call("evidence-of-two-apps")));
    });

    it("a record with a member more than this reader knows is refused, though it reads as one", () => {
        const action = psio.record("TxAction", { service: psio.u64, method: psio.u64, data: psio.bytes });
        const piece = psio.record("Evidence", { verifyService: psio.u64, claim: psio.bytes, proof: psio.bytes });
        const send = psio.record("Submit", { actions: psio.list(action), evidence: psio.optional(psio.list(piece)), evidenceBy: psio.optional(psio.list(psio.u64)), own: psio.optional(psio.list(psio.u32)) });
        const More = psio.record("SubmitCall", {
            from: psio.u64,
            app: psio.u64,
            origin: psio.u64,
            root: psio.u64,
            fuel: psio.u32,
            ownView: psio.bool,
            confirm: psio.bool,
            joined: psio.list(psio.record("Joined", { service: psio.u64, how: psio.u8 })),
            submit: send,
            permission: psio.optional(psio.utf8),
            under: psio.optional(psio.u64),
            more: psio.optional(psio.u32),
        });
        const members = stated(call("under-a-permission"));
        // (The member absent: the very bytes of a record that has no such member, and they are read.)
        expect(callOf(More.encodeChecked({ ...members, more: null }))).toEqual(members);
        expect(() => callOf(More.encodeChecked({ ...members, more: 5 }))).toThrow(/^not a transaction as the broker hands it out in its one form$/);
    });

    it("no bytes are no such record, and neither is a send without the call it is handed out in", () => {
        expect(() => callOf(new Uint8Array(0))).toThrow(/^not a transaction as the broker hands it out$/);
        // (The bytes the broker's file states for a bare send: no host is handed a send outside its call.)
        const bare = SENDS.find((s) => s.name === "evidence-and-own")!;
        expect(() => callOf(fromHex(bare.packed))).toThrow(/^not a transaction as the broker hands it out/);
    });

    it("a record cut short in its last member is no such record", () => {
        // (Its last member is the service it goes under, eight bytes: seven are no account.)
        const whole = packedOf("under-a-permission");
        expect(() => callOf(whole.subarray(0, whole.length - 1))).toThrow(/^not a transaction as the broker hands it out/);
    });
});

describe("what this host hands the broker, packed", () => {
    it("the list of an app's verify services: every case of the broker's file packs to the bytes the file states (a list that could not be read is another record than the empty list)", () => {
        expect(LISTS.map((l) => l.name)).toEqual(expect.arrayContaining(["a-list", "an-empty-list", "not-read"]));
        for (const l of LISTS) expect(toHex(packVerifiers(l.list === null ? undefined : l.list.map((service) => BigInt(service)))), l.name).toBe(l.packed);
    });

    it("what became of a transaction: every case of the library's file packs to the bytes the file states, each member there or not", () => {
        expect(APPLIED.map((a) => a.name)).toEqual(expect.arrayContaining(["id-block-answers", "no-id-block-number-only", "id-alone", "the-plugin-added-no-action", "nothing-known"]));
        const said = (a: Became): Applied => ({
            ...(a.id === null ? {} : { id: fromHex(a.id) }),
            ...(a.blockNumber === null ? {} : { block: { number: Number(a.blockNumber), id: a.blockId ?? "" } }),
            ...(a.answers === null ? {} : { answers: a.answers.map(fromHex) }),
        });
        for (const a of APPLIED) expect(toHex(packApplied(said(a))), a.name).toBe(a.packed);
    });

    it("an id that is not 32 bytes is not packed", () => {
        expect(() => packApplied({ id: new Uint8Array(31) })).toThrow(/^a transaction's id is 32 bytes$/);
        expect(() => packApplied({ id: new Uint8Array(33) })).toThrow(/^a transaction's id is 32 bytes$/);
    });
});

// The tests of the host hand it a transaction through ../test/handed-out.ts, which declares the records a second
// time (its own writer of a call, its own reader of what the host packed). Those declarations are the broker's too:
describe("the tests' own writer and readers of these records are held to the same cases", () => {
    const written = (c: Call): WrittenCall => {
        const s = SENDS.find((send) => send.name === c.submit)!;
        return {
            from: BigInt(c.from),
            app: BigInt(c.app),
            origin: BigInt(c.origin),
            root: BigInt(c.root),
            fuel: Number(c.fuel),
            ownView: c.ownView,
            confirm: c.confirm,
            joined: c.joined.map((j) => ({ service: BigInt(j.service), how: Number(j.how) })),
            actions: s.actions.map((a) => ({ service: BigInt(a.service), method: BigInt(a.method), data: a.data })),
            evidence: s.evidence && s.evidence.map((piece) => ({ verify_service: BigInt(piece.verifyService), claim: piece.claim, proof: piece.proof })),
            evidence_by: s.evidenceBy && s.evidenceBy.map((app) => BigInt(app)),
            own: s.own && s.own.map((place) => Number(place)),
            permission: c.permission,
            under: c.under === null ? null : BigInt(c.under),
        };
    };
    it("a call a test writes packs to the bytes the broker's file states, for every case", () => {
        for (const c of CALLS) expect(toHex(packedCall(written(c))), c.name).toBe(c.packed);
    });
    it("what a test reads of a packed result and of a packed list is what the files state, for every case", () => {
        for (const a of APPLIED)
            expect(appliedOf(fromHex(a.packed)), a.name).toEqual({
                ...(a.id === null ? {} : { id: a.id }),
                ...(a.blockNumber === null ? {} : { block: { number: Number(a.blockNumber), id: a.blockId ?? "" } }),
                ...(a.answers === null ? {} : { answers: a.answers }),
            });
        for (const l of LISTS) expect(verifiersOf(fromHex(l.packed)), l.name).toEqual(l.list === null ? null : l.list.map((service) => BigInt(service)));
    });
});
