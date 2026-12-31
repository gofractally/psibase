// @vitest-environment node
// A PLUGIN'S SEND AS THE BROKER PACKS IT, read by this host (transaction.ts `submitOf`) and held to the broker's own
// cases: rust/psibase_broker/tests/data/packed-submits.json, section `submits`, which
// rust/psibase_broker/tests/packed_submits.rs writes and holds to the Rust records. The file is read, not copied.
// In it a number is decimal digits in a string and bytes are hex; a member whose name ends in Text is for a person
// and is not read here.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import { fromHex } from "./host";
import { type Submit, submitOf } from "./transaction";

type Case = {
    name: string;
    actions: { service: string; method: string; data: string }[];
    evidence: { verifyService: string; claim: string; proof: string }[] | null;
    evidenceBy: string[] | null;
    own: string[] | null;
    packed: string;
};
const CASES = (JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../rust/psibase_broker/tests/data/packed-submits.json"), "utf8")) as { submits: Case[] }).submits;
const named = (name: string) => CASES.find((c) => c.name === name)!;
const packedOf = (name: string) => fromHex(named(name).packed);

/** What a case says its record holds: every number whole, `null` where the record has no such member. */
const stated = (c: Case): Submit => ({
    actions: c.actions.map((a) => ({ service: BigInt(a.service), method: BigInt(a.method), data: fromHex(a.data) })),
    evidence: c.evidence && c.evidence.map((piece) => ({ verifyService: BigInt(piece.verifyService), claim: fromHex(piece.claim), proof: fromHex(piece.proof) })),
    evidenceBy: c.evidenceBy && c.evidenceBy.map((app) => BigInt(app)),
    own: c.own && c.own.map((place) => Number(place)),
});

describe("a plugin's send as the broker packs it", () => {
    it("every case of the broker's file reads as the members the file states, each in its place", () => {
        expect(CASES.map((c) => c.name)).toEqual(
            expect.arrayContaining([
                "own-no-evidence",
                "none-of-the-three",
                "evidence-and-own",
                "evidence-without-who",
                "fuel-leads-own-moved",
                "own-empty",
                "hashed-service-and-hashed-method",
                "numbered-service",
                "arguments-with-zeros-and-none",
            ]),
        );
        for (const c of CASES) expect(submitOf(fromHex(c.packed)), c.name).toEqual(stated(c));
    });

    it("a member the record does not have is not that member, empty", () => {
        expect(submitOf(packedOf("none-of-the-three"))).toMatchObject({ evidence: null, evidenceBy: null, own: null });
        expect(submitOf(packedOf("own-empty")).own).toEqual([]);
        const without = submitOf(packedOf("evidence-without-who"));
        expect([without.evidence?.length, without.evidenceBy]).toEqual([1, null]);
    });

    it("a number is read whole: a service and a method numbered by a hash, and an account with a number after its name", () => {
        expect(submitOf(packedOf("hashed-service-and-hashed-method")).actions).toEqual([{ service: 17047781856039680768n, method: 12260055885296307062n, data: Uint8Array.of(1) }]);
        const both = submitOf(packedOf("evidence-and-own"));
        expect([both.evidence?.[1].verifyService, both.evidenceBy]).toEqual([1168318515686408447n, [91772964424024064n, 1168318515686408192n]]);
    });

    it("what is read is the reader's own copy: the bytes written over afterwards change nothing that was read", () => {
        const packed = packedOf("evidence-and-own");
        const read = submitOf(packed);
        packed.fill(0xee);
        expect(read).toEqual(stated(named("evidence-and-own")));
    });

    it("a record with a member more than this reader knows is refused, though it reads as one", () => {
        const action = psio.record("TxAction", { service: psio.u64, method: psio.u64, data: psio.bytes });
        const piece = psio.record("Evidence", { verifyService: psio.u64, claim: psio.bytes, proof: psio.bytes });
        const More = psio.record("Submit", {
            actions: psio.list(action),
            evidence: psio.optional(psio.list(piece)),
            evidenceBy: psio.optional(psio.list(psio.u64)),
            own: psio.optional(psio.list(psio.u32)),
            more: psio.optional(psio.u32),
        });
        const members = stated(named("evidence-and-own"));
        // (The member absent: the very bytes of a record that has no such member, and they are read.)
        expect(submitOf(More.encodeChecked({ ...members, more: null }))).toEqual(members);
        expect(() => submitOf(More.encodeChecked({ ...members, more: 5 }))).toThrow(/^not a send as the broker packs it in its one form$/);
    });

    it("no bytes are no such record", () => {
        expect(() => submitOf(new Uint8Array(0))).toThrow(/^not a send as the broker packs it$/);
    });

    it("a record cut short in its last member is no such record", () => {
        // (Its last member is the places of the plugin's own actions, four bytes each: three bytes are no place.)
        const whole = packedOf("own-no-evidence");
        expect(() => submitOf(whole.subarray(0, whole.length - 1))).toThrow(/^not a send as the broker packs it/);
    });
});
