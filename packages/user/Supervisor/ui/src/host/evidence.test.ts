// EVIDENCE in a client plugin's transaction, on the browser host's side:
// the check before signing (consent.ts, EVIDENCE), what leaves compared
// with what was checked (`sameSigned`), and the host's list of an app's
// verify services (verifiers.ts). The rules are the design page's
// ("Evidence in a transaction") and the terminal driver's.
import { describe, expect, it } from "vitest";

import {
    type Checked,
    type Claims,
    type ConsentStores,
    type Evidence,
    KEY_VERIFIERS,
    MAX_CLAIM,
    MAX_EVIDENCE,
    MAX_PROOF,
    MAX_PROOFS_TOTAL,
    SIGNER_MAX_EVIDENCE_BYTES,
    SIGNER_MAX_PROOF,
    checkHostTransaction,
    checkSubmit,
    evidenceOutOfBounds,
    sameSigned,
    signerOutOfBounds,
    whyNotSigned,
} from "./consent";
import { NO_ARGUMENTS, type PackedClaim, type Transfer, accountNumber, claimsOf, packSignedTransaction, packTransaction, packTransfer, signedOf } from "./transaction";
import * as psio from "../../../../../../external/psio/js/src/index";
import { MAX_PACKAGE_SERVICES, allowedVerifiers, packageServices, readVerifiers, tooManyServices } from "./verifiers";

const n = (name: string) => accountNumber(name)!;
type Act = { service: string; method: string; data: Uint8Array };
const act = (service: string, method = "act", data: Uint8Array = Uint8Array.of(1, 2, 3)): Act => ({ service, method, data });
const piece = (verifyService = "bridgev", claim: Uint8Array = Uint8Array.of(7, 7), proof: Uint8Array = Uint8Array.of(9, 9, 9), by = "bridge"): Evidence => ({ verifyService, claim, proof, by });

/** A browser where alice is entered at every app; the host's list for the bridge is itself and `bridgev`. */
const stores = (list: Record<string, string[] | undefined> | "none" | "throws" = { bridge: ["bridge", "bridgev"] }, asked: string[] = []): ConsentStores => ({
    enteredAs: async () => "alice",
    autoFill: async () => ({ ok: true, setting: { token: 1, capacity: 1000n, thresholdPercent: 20 } }),
    ...(list === "none"
        ? {}
        : {
              verifiers: async (app: string) => {
                  asked.push(app);
                  if (list === "throws") throw new Error("the node did not answer");
                  return list[app];
              },
          }),
});
const claims = (change: Partial<Claims> = {}): Claims => ({ user: "alice", page: "bridge", opener: "bridge", under: undefined, fuel: 0, confirm: false, ...change });
const packed = (actions: Act[]) => packTransaction(actions.map((a) => ({ sender: "alice", ...a })));
const check = async (actions: Act[], change: Partial<Claims> = {}, s: ConsentStores = stores()) => {
    const result = await checkHostTransaction(packed(actions), claims(change), s);
    return result.ok ? result.checked : result.why;
};
const why = async (...args: Parameters<typeof check>) => {
    const result = await check(...args);
    return typeof result === "string" ? result : "SIGNED";
};

describe("EVIDENCE: carried by the app's own transaction, with verify services the HOST lists", () => {
    it("is checked: the app's own actions, a verify service on the host's list; the answer is exactly the claims and proofs to carry, in order", async () => {
        const evidence = [piece("bridgev", Uint8Array.of(1), Uint8Array.of(2, 3)), piece("bridge", Uint8Array.of(4, 5), new Uint8Array(0))];
        const checked = (await check([act("bridge", "deposit")], { evidence })) as Checked;
        expect(checked.branch).toBe("own");
        expect(checked.evidence).toEqual([
            { verifyService: "bridgev", claim: { service: n("bridgev"), data: Uint8Array.of(1) }, proof: Uint8Array.of(2, 3) },
            { verifyService: "bridge", claim: { service: n("bridge"), data: Uint8Array.of(4, 5) }, proof: new Uint8Array(0) },
        ]);
    });
    it("what was checked is a copy: bytes the caller changes afterwards are not what is compared", async () => {
        const evidence = [piece()];
        const checked = (await check([act("bridge")], { evidence })) as Checked;
        evidence[0].claim[0] = 0xff;
        evidence[0].proof[0] = 0xff;
        expect(checked.evidence[0]).toEqual({ verifyService: "bridgev", claim: { service: n("bridgev"), data: Uint8Array.of(7, 7) }, proof: Uint8Array.of(9, 9, 9) });
    });
    it("COPIED FIRST: what the caller changes WHILE the check waits (for the key store, for the chain's list) is neither tested nor answered", async () => {
        // The piece is a listed verify service's when the check begins; while the list is read it is made
        // another account's, with other bytes. What is tested against the list, and answered, is the copy.
        const evidence = [piece("bridgev", Uint8Array.of(7, 7), Uint8Array.of(9, 9, 9))];
        const during: ConsentStores = {
            ...stores(),
            verifiers: async () => {
                evidence[0].verifyService = "tokens";
                evidence[0].claim.fill(0xff);
                evidence[0].proof.fill(0xff);
                evidence.push(piece("verify-sig"));
                return ["bridge", "bridgev"];
            },
        };
        const checked = (await check([act("bridge")], { evidence }, during)) as Checked;
        expect(checked.evidence).toEqual([{ verifyService: "bridgev", claim: { service: n("bridgev"), data: Uint8Array.of(7, 7) }, proof: Uint8Array.of(9, 9, 9) }]);
        // The same while the key store is asked who is entered (the first thing awaited when there is no fuel).
        const second = [piece("bridgev", Uint8Array.of(1), Uint8Array.of(2))];
        const earlier: ConsentStores = {
            ...stores(),
            enteredAs: async () => {
                second[0].verifyService = "tokens";
                second[0].claim[0] = 0xee;
                return "alice";
            },
        };
        expect(((await check([act("bridge")], { evidence: second }, earlier)) as Checked).evidence[0]).toMatchObject({ verifyService: "bridgev", claim: { data: Uint8Array.of(1) } });
        // And a name that reads differently each time it is read is read once.
        let reads = 0;
        const shifty = { claim: Uint8Array.of(1), proof: Uint8Array.of(2), by: "bridge" } as Evidence;
        Object.defineProperty(shifty, "verifyService", { get: () => (reads++ === 0 ? "bridgev" : "verify-sig"), enumerable: true });
        expect(((await check([act("bridge")], { evidence: [shifty] })) as Checked).evidence[0].verifyService).toBe("bridgev");
        expect(reads).toBe(1);
    });
    it("no evidence: nothing is asked of the chain, and the checked evidence is empty", async () => {
        const asked: string[] = [];
        const checked = (await check([act("bridge")], {}, stores({ bridge: ["bridge"] }, asked))) as Checked;
        expect(checked.evidence).toEqual([]);
        expect((await check([act("bridge")], { evidence: [] }, stores({}, asked))) as Checked).toMatchObject({ evidence: [] });
        expect(asked).toEqual([]);
    });
    it("the list is asked for the app whose plugin ATTACHED the piece (`by`), whatever the plugin that submitted is called", async () => {
        const asked: string[] = [];
        await check([act("bridge")], { evidence: [piece()], opener: "other" }, stores(undefined, asked));
        expect(asked).toEqual(["bridge"]);
    });
    // A PIECE ANOTHER APP'S PLUGIN ATTACHED (`tx_prove`): bridge's page, bridge's own action, and relay's plugin,
    // handed the transaction, attaching relay's own package's verifier. The actions are judged against the page
    // as always; each piece against the list of the app that attached it.
    const RELAY = { bridge: ["bridge", "bridgev"], relay: ["relay", "verify-rly"] };
    const fromRelay = (verifyService = "verify-rly") => piece(verifyService, Uint8Array.of(3, 3), Uint8Array.of(5), "relay");
    it("ATTACHED BY ANOTHER APP'S PLUGIN: relay's piece with relay's own verifier is signed for bridge's page, in the order attached, each list read once", async () => {
        const asked: string[] = [];
        const checked = (await check([act("bridge", "receive")], { evidence: [fromRelay(), piece("bridge"), fromRelay("relay")] }, stores(RELAY, asked))) as Checked;
        expect(checked.branch).toBe("own");
        expect(checked.evidence.map((e) => e.verifyService)).toEqual(["verify-rly", "bridge", "relay"]);
        expect(checked.evidence[0]).toEqual({ verifyService: "verify-rly", claim: { service: n("verify-rly"), data: Uint8Array.of(3, 3) }, proof: Uint8Array.of(5) });
        expect(asked).toEqual(["relay", "bridge"]);
    });
    it("ATTACHED: the page's own plugin naming relay's verifier ITSELF is refused, and so is relay naming bridge's or another package's", async () => {
        // The same bytes, said to be bridge's own piece.
        expect(await why([act("bridge")], { evidence: [piece("verify-rly", Uint8Array.of(3, 3), Uint8Array.of(5), "bridge")] }, stores(RELAY))).toBe("evidence: verify-rly is not a verify service of bridge's");
        expect(await why([act("bridge")], { evidence: [fromRelay("bridgev")] }, stores(RELAY))).toBe("evidence: bridgev is not a verify service of relay's");
        expect(await why([act("bridge")], { evidence: [fromRelay("verify-oth")] }, stores({ ...RELAY, other: ["other", "verify-oth"] }))).toBe("evidence: verify-oth is not a verify service of relay's");
        // A good piece beside a bad one: nothing is signed.
        expect(await why([act("bridge")], { evidence: [fromRelay(), fromRelay("tokens")] }, stores(RELAY))).toBe("evidence: tokens is not a verify service of relay's");
    });
    it("ATTACHED: a key verifier is refused whoever attached it and whatever a list says; an app whose list cannot be read brings nothing", async () => {
        for (const key of KEY_VERIFIERS)
            expect(await why([act("bridge")], { evidence: [fromRelay(key)] }, stores({ ...RELAY, relay: ["relay", ...KEY_VERIFIERS] })), key).toBe("evidence: a key verifier checks signatures, not evidence");
        expect(await why([act("bridge")], { evidence: [fromRelay()] }, stores({ bridge: ["bridge", "bridgev"] }))).toBe("evidence: the network could not be asked which verify services are relay's");
        expect(await why([act("bridge")], { evidence: [fromRelay()] }, stores("none"))).toMatch(/could not be asked which verify services are relay's/);
    });
    it("ATTACHED: who attached a piece must be said, and be an app's name: otherwise it is refused, not taken as the page's", async () => {
        for (const by of [undefined, "", 7, "Not An App", "x-admin"]) {
            const evidence = [{ ...piece("bridge"), by: by as unknown as string }];
            expect(await why([act("bridge")], { evidence }), String(by)).toBe("evidence: who attached a piece is not said");
        }
    });
    it("BESIDE A JOINED ACTION (gofractally/psibase#2463): relay's proof and the wallet's allowed transfer in the bridge's one transaction; each piece still held to its attacher's own list", async () => {
        const receive = [act("bridge", "receive"), act("tokens", "transfer")];
        const joined = [{ service: "tokens", how: "once" }];
        const checked = (await check(receive, { joined, evidence: [fromRelay()] }, stores(RELAY))) as Checked;
        expect(checked.branch).toBe("joined");
        expect(checked.actions.map((a) => a.service)).toEqual([n("bridge"), n("tokens")]);
        expect(checked.evidence).toEqual([{ verifyService: "verify-rly", claim: { service: n("verify-rly"), data: Uint8Array.of(3, 3) }, proof: Uint8Array.of(5) }]);
        // The piece's attacher joined with an action too: the same.
        expect(((await check([act("bridge"), act("relay", "deliver")], { joined: [{ service: "relay", how: "once" }], evidence: [fromRelay()] }, stores(RELAY))) as Checked).branch).toBe("joined");
        // What a piece is held to does not loosen: another app's verifier, the joined service's verifier named by another, a key verifier, no list.
        expect(await why(receive, { joined, evidence: [fromRelay("bridgev")] }, stores(RELAY))).toBe("evidence: bridgev is not a verify service of relay's");
        expect(await why(receive, { joined, evidence: [piece("tokens", Uint8Array.of(1), Uint8Array.of(1), "relay")] }, stores({ ...RELAY, tokens: ["tokens"] }))).toBe("evidence: tokens is not a verify service of relay's");
        expect(await why(receive, { joined, evidence: [fromRelay("verify-sig")] }, stores(RELAY))).toBe("evidence: a key verifier checks signatures, not evidence");
        expect(await why(receive, { joined, evidence: [fromRelay()] }, stores("none"))).toMatch(/^evidence: the network could not be asked/);
        // And the action beside it is held to ITS rule: without the wallet's word it is not signed, evidence or not.
        expect(await why(receive, { evidence: [fromRelay()] }, stores(RELAY))).toMatch(/an action of another service is not signed for a page of bridge/);
    });
    it("ATTACHED: the ACTIONS are judged as ever. With another app's action beside it, under a permission, to be confirmed, or from the terminal page: refused", async () => {
        // The joiner also added its own action: not the page's own transaction.
        expect(await why([act("bridge"), act("relay", "deliver")], { evidence: [fromRelay()] }, stores(RELAY))).toMatch(/an action of another service is not signed for a page of bridge/);
        // Only relay's action, from bridge's page: not OWN either.
        expect(await why([act("relay", "deliver")], { evidence: [fromRelay()], opener: "relay" }, stores(RELAY))).toMatch(/an action of another service is not signed for a page of bridge/);
        expect(await why([act("bridge")], { confirm: true, evidence: [fromRelay()] }, stores(RELAY))).toMatch(/^evidence: .* it is not asked about$/);
        expect(await why([act("relay")], { under: "relay", evidence: [fromRelay()] }, stores(RELAY))).toBe("evidence: a transaction with evidence is not signed under a standing permission");
        expect(await why([act("bridge")], { shell: "cli", evidence: [fromRelay()] }, stores(RELAY))).toMatch(/evidence: .* not from the terminal page/);
        // The bounds are the transaction's, whoever attached: a ninth piece.
        expect(await why([act("bridge")], { evidence: [...Array.from({ length: 4 }, () => piece("bridge")), ...Array.from({ length: 5 }, () => fromRelay())] }, stores(RELAY))).toMatch(/at most 8 pieces/);
    });
    it("DEFAULT DENY: no list here, a list that could not be read, a reader that throws", async () => {
        const evidence = [piece("bridge")];
        expect(await why([act("bridge")], { evidence }, stores("none"))).toMatch(/could not be asked which verify services/);
        expect(await why([act("bridge")], { evidence }, stores({ bridge: undefined }))).toMatch(/could not be asked which verify services/);
        expect(await why([act("bridge")], { evidence }, stores("throws"))).toMatch(/^unexpected: /);
    });
    it("refused: a verify service that is not on the host's list (another app's, the page's own when the list lacks it, one that is no account)", async () => {
        expect(await why([act("bridge")], { evidence: [piece("tokens")] })).toBe("evidence: tokens is not a verify service of bridge's");
        expect(await why([act("bridge")], { evidence: [piece("bridgev"), piece("shop")] })).toBe("evidence: shop is not a verify service of bridge's");
        expect(await why([act("bridge")], { evidence: [piece("bridge")] }, stores({ bridge: [] }))).toBe("evidence: bridge is not a verify service of bridge's");
        expect(await why([act("bridge")], { evidence: [piece("Not An Account")] })).toBe("evidence: a verify service is not an account");
        expect(await why([act("bridge")], { evidence: [{ ...piece(), verifyService: 7 as unknown as string }] })).toBe("evidence: a verify service is not an account");
    });
    it("refused: a KEY VERIFIER, though the list names it", async () => {
        for (const key of KEY_VERIFIERS)
            expect(await why([act("bridge")], { evidence: [piece(key)] }, stores({ bridge: ["bridge", ...KEY_VERIFIERS] }))).toBe("evidence: a key verifier checks signatures, not evidence");
    });
    it("refused: under a standing permission, though the permission stands", async () => {
        expect(await why([act("tokens")], { page: "shop", under: "tokens" }, stores({}))).toBe("SIGNED");
        expect(await why([act("tokens")], { page: "shop", under: "tokens", evidence: [piece("tokens")] }, stores({ shop: ["shop", "tokens"], tokens: ["tokens"] }))).toBe(
            "evidence: a transaction with evidence is not signed under a standing permission",
        );
    });
    it("refused, not asked about: a transaction with evidence that would need the user's word", async () => {
        expect(await why([act("bridge")], { confirm: true, evidence: [piece()] })).toMatch(/^evidence: .* it is not asked about$/);
    });
    it("refused: an action of another service beside the evidence (it is the app's own transaction's alone)", async () => {
        expect(await why([act("bridge"), act("tokens")], { evidence: [piece()] })).toMatch(/an action of another service is not signed for a page of bridge/);
    });
    it("a fuel prefix of the pinned shape may lead it, as it may any own transaction", async () => {
        const refill: Transfer = {
            token: 1,
            from: { trustee: n("alice"), beneficiary: n("alice"), kind: 0, tag: 0n },
            to: { trustee: n("vserver"), beneficiary: n("alice"), kind: 31, tag: 0n },
            amount: 801n,
            memo: "Refilling resource buffer",
            data: new Uint8Array(0),
            flags: 0,
            terms: 0,
        };
        const actions = [act("tokens", "transfer", packTransfer(refill)), act("vserver", "refresh_res", NO_ARGUMENTS), act("bridge", "deposit")];
        expect(await why(actions, { fuel: 2, evidence: [piece()] })).toBe("SIGNED");
    });
    it("`checkSubmit` hands the broker's evidence to the check", async () => {
        const request = { actions: [act("bridge")], confirm: false, under: undefined, fuel: 0, opener: "bridge" };
        expect((await checkSubmit({ ...request, evidence: [piece()] }, "bridge", "alice", stores())).evidence).toHaveLength(1);
        await expect(checkSubmit({ ...request, evidence: [piece("tokens")] }, "bridge", "alice", stores())).rejects.toThrow(/tokens is not a verify service of bridge's/);
    });
});

describe("EVIDENCE BOUNDS: the contract's, checked again before signing", () => {
    const bytes = (length: number) => new Uint8Array(length);
    it("are the runtime's numbers (psibase_client_plugin::host)", () => {
        expect([MAX_EVIDENCE, MAX_PROOF, MAX_PROOFS_TOTAL, MAX_CLAIM]).toEqual([8, 1 << 20, 1 << 20, 64]);
        expect([...KEY_VERIFIERS]).toEqual([
            "verify-sig",
            "verify-k1",
            "verify-r1",
            "verify-br1",
            "verify-384",
        ]);
    });
    it("at most 8 pieces; a claim 1 to 64 bytes; a proof at most 1 MiB; the proofs at most 1 MiB together", () => {
        const many = (count: number) => Array.from({ length: count }, () => piece());
        expect(evidenceOutOfBounds(many(8))).toBeUndefined();
        expect(evidenceOutOfBounds(many(9))).toBe("a transaction carries at most 8 pieces of evidence");
        expect(evidenceOutOfBounds([piece("bridgev", bytes(64))])).toBeUndefined();
        expect(evidenceOutOfBounds([piece("bridgev", bytes(65))])).toBe("a claim is 1 to 64 bytes");
        expect(evidenceOutOfBounds([piece("bridgev", bytes(0))])).toBe("a claim is 1 to 64 bytes");
        expect(evidenceOutOfBounds([piece("bridgev", bytes(1), bytes(MAX_PROOF))])).toBeUndefined();
        expect(evidenceOutOfBounds([piece("bridgev", bytes(1), bytes(MAX_PROOF + 1))])).toBe(`a proof is at most ${MAX_PROOF} bytes`);
        expect(evidenceOutOfBounds([piece("bridgev", bytes(1), bytes(MAX_PROOF / 2)), piece("bridgev", bytes(1), bytes(MAX_PROOF / 2 + 1))])).toBe(
            `the proofs of one transaction are at most ${MAX_PROOFS_TOTAL} bytes together`,
        );
        expect(evidenceOutOfBounds([{ verifyService: "bridgev", claim: "07" as unknown as Uint8Array, proof: bytes(1), by: "bridge" }])).toBe("a claim and a proof are bytes");
    });
    it("out of bounds is refused by the check, before the chain is asked for the list", async () => {
        const asked: string[] = [];
        expect(await why([act("bridge")], { evidence: Array.from({ length: 9 }, () => piece()) }, stores(undefined, asked))).toBe("evidence: a transaction carries at most 8 pieces of evidence");
        expect(await why([act("bridge")], { evidence: [piece("bridgev", bytes(0))] }, stores(undefined, asked))).toBe("evidence: a claim is 1 to 64 bytes");
        expect(await why([act("bridge")], { evidence: "all of it" as unknown as Evidence[] }, stores(undefined, asked))).toBe("the evidence is not a list");
        expect(asked).toEqual([]);
    });
});

describe("THE SIGNER'S BOUNDS: what the browser's key store signs with is less than the contract allows (`signerOutOfBounds`)", () => {
    const bytes = (length: number) => new Uint8Array(length);
    const checkedOf = (list: [number, number][]): Checked["evidence"] => list.map(([claim, proof]) => ({ verifyService: "bridgev", claim: { service: n("bridgev"), data: bytes(claim) }, proof: bytes(proof) }));
    it("are the legacy transact plugin's numbers (packages/system/Transact/plugin/shared/open_tx_table.rs, add_evidence), read from its source", async () => {
        const fs = await import("node:fs");
        const path = await import("node:path");
        // (vitest runs in packages/user/Supervisor/ui.)
        const source = fs.readFileSync(path.resolve(process.cwd(), "../../../system/Transact/plugin/shared/open_tx_table.rs"), "utf8");
        expect(source).toContain(`proof.len() > ${SIGNER_MAX_PROOF}`);
        expect(source).toContain(`bytes + claim.rawData.len() + proof.len() > ${String(SIGNER_MAX_EVIDENCE_BYTES).replace(/(\d)(?=(\d{3})+$)/g, "$1_")}`);
        expect([SIGNER_MAX_PROOF, SIGNER_MAX_EVIDENCE_BYTES]).toEqual([262144, 1048576]);
        // Both are below the contract's: this is why the host has words of its own.
        expect(SIGNER_MAX_PROOF).toBeLessThan(MAX_PROOF);
        expect(SIGNER_MAX_EVIDENCE_BYTES).toBeLessThanOrEqual(MAX_PROOFS_TOTAL);
    });
    it("one proof: 262,144 bytes are taken, one more is not", () => {
        expect(signerOutOfBounds(checkedOf([[1, SIGNER_MAX_PROOF]]))).toBeUndefined();
        expect(signerOutOfBounds(checkedOf([[1, SIGNER_MAX_PROOF + 1]]))).toBe(
            "a proof of 262145 bytes is more than this browser's key store signs with (262144) until signing is the vault's",
        );
        expect(signerOutOfBounds([])).toBeUndefined();
    });
    it("THE TOTAL-SIZE MISMATCH: the signer counts claims AND proofs, at most 1,048,576; the contract counts the proofs alone", () => {
        // Four proofs of 262,144 bytes are exactly 1 MiB of proofs: within every bound of the contract...
        const four: [number, number][] = [1, 2, 3, 4].map(() => [1, SIGNER_MAX_PROOF]);
        const asEvidence = four.map(([claim, proof]) => piece("bridgev", bytes(claim), bytes(proof)));
        expect(evidenceOutOfBounds(asEvidence)).toBeUndefined();
        // ...and four bytes of claims over what the signer takes: refused by the host, in its words.
        expect(signerOutOfBounds(checkedOf(four))).toBe(
            "claims and proofs of 1048580 bytes together are more than this browser's key store signs with (1048576) until signing is the vault's",
        );
        // Exactly the signer's bound is taken; one byte more, in a claim or in a proof, is not.
        const exact: [number, number][] = [[1, SIGNER_MAX_PROOF], [1, SIGNER_MAX_PROOF], [1, SIGNER_MAX_PROOF], [1, SIGNER_MAX_PROOF - 4]];
        expect(signerOutOfBounds(checkedOf(exact))).toBeUndefined();
        expect(signerOutOfBounds(checkedOf([...exact.slice(0, 3), [2, SIGNER_MAX_PROOF - 4]]))).toMatch(/^claims and proofs of 1048577 bytes together/);
        expect(signerOutOfBounds(checkedOf([...exact.slice(0, 3), [1, SIGNER_MAX_PROOF - 3]]))).toMatch(/^claims and proofs of 1048577 bytes together/);
    });
});

describe("what leaves is what was checked: the claims and the proofs too (`whyNotSigned`, `sameSigned`)", () => {
    const tapos = { expiration: 1_800_000_000n, refBlockSuffix: 7, flags: 0, refBlockIndex: 3 };
    const KEY: PackedClaim = { service: n("verify-sig"), data: Uint8Array.of(0xaa, 0xbb) };
    const SIGNATURE = Uint8Array.of(0x51, 0x67);
    /** What the key store did for this transaction: one signature, with that key. */
    const MADE = [{ key: KEY.data, signature: SIGNATURE }];
    const actions = [act("bridge", "deposit")];
    const evidence = [piece("bridgev", Uint8Array.of(1), Uint8Array.of(2, 3)), piece("bridge", Uint8Array.of(4, 5), Uint8Array.of(6))];
    const asClaims = (list: Evidence[]): PackedClaim[] => list.map((e) => ({ service: n(e.verifyService), data: e.claim }));
    const signed = (list: Act[], claimList: PackedClaim[], proofs: Uint8Array[]) =>
        packSignedTransaction(packTransaction(list.map((a) => ({ sender: "alice", ...a })), tapos, claimList), proofs);
    const checkedWith = async (list: Evidence[]) => (await check(actions, { evidence: list })) as Checked;

    it("the claims and proofs of a signed transaction are read back as packed", () => {
        const bytes = signed(actions, [KEY, ...asClaims(evidence)], [SIGNATURE, evidence[0].proof, evidence[1].proof]);
        const { transaction, proofs } = signedOf(bytes);
        expect(claimsOf(transaction)).toEqual([KEY, ...asClaims(evidence)]);
        expect(proofs).toEqual([SIGNATURE, evidence[0].proof, evidence[1].proof]);
    });
    it("with evidence: the key's claim then the evidence's, the signature then the evidence's proofs, in the plugin's order", async () => {
        const checked = await checkedWith(evidence);
        const bytes = signed(actions, [KEY, ...asClaims(evidence)], [SIGNATURE, evidence[0].proof, evidence[1].proof]);
        expect(whyNotSigned(bytes, checked, MADE)).toBeUndefined();
        expect(sameSigned(bytes, checked, MADE)).toBe(true);
    });
    it("without evidence: the key store's own claim and proof (one, of a key verifier; or none, for an account that signs with no key) and nothing else", async () => {
        const checked = await checkedWith([]);
        expect(sameSigned(signed(actions, [KEY], [SIGNATURE]), checked, MADE)).toBe(true);
        // A claim or a proof nobody checked:
        expect(sameSigned(signed(actions, [KEY, asClaims(evidence)[0]], [SIGNATURE, evidence[0].proof]), checked, MADE)).toBe(false);
        expect(sameSigned(signed(actions, [KEY], [SIGNATURE, Uint8Array.of(1)]), checked, MADE)).toBe(false);
        expect(sameSigned(signed(actions, [KEY, KEY], [SIGNATURE, SIGNATURE]), checked, MADE)).toBe(false);
        // None at all (an account whose auth service asks for no key): as it is signed today, and nothing was signed.
        expect(sameSigned(signed(actions, [], []), checked, [])).toBe(true);
        // A proof with no claim, and a first claim that is not a key's:
        expect(sameSigned(signed(actions, [], [SIGNATURE]), checked, [])).toBe(false);
        expect(sameSigned(signed(actions, [{ service: n("bridgev"), data: Uint8Array.of(1) }], [SIGNATURE]), checked, MADE)).toBe(false);
    });
    it("THE LEADING CLAIM IS THE KEY THE KEY STORE SIGNED WITH, and the first proof the signature it made: not any key verifier's claim with any bytes", async () => {
        for (const checked of [await checkedWith([]), await checkedWith(evidence)]) {
            const rest = checked.evidence.length ? asClaims(evidence) : [];
            const restProofs = checked.evidence.length ? [evidence[0].proof, evidence[1].proof] : [];
            const good = signed(actions, [KEY, ...rest], [SIGNATURE, ...restProofs]);
            expect(whyNotSigned(good, checked, MADE)).toBeUndefined();
            // Another key's bytes in the claim (of the same verifier, of another key verifier):
            expect(whyNotSigned(signed(actions, [{ ...KEY, data: Uint8Array.of(0xaa, 0xbc) }, ...rest], [SIGNATURE, ...restProofs]), checked, MADE)).toMatch(/its key claim is not the key the key store signed with$/);
            expect(whyNotSigned(signed(actions, [{ ...KEY, data: Uint8Array.of(0xaa) }, ...rest], [SIGNATURE, ...restProofs]), checked, MADE)).toMatch(/its key claim is not the key the key store signed with$/);
            // The key store signed with another key than the claim's:
            expect(whyNotSigned(good, checked, [{ key: Uint8Array.of(1, 2), signature: SIGNATURE }])).toMatch(/its key claim is not the key the key store signed with$/);
            // Another first proof than the signature that was made:
            expect(whyNotSigned(signed(actions, [KEY, ...rest], [Uint8Array.of(0x51, 0x68), ...restProofs]), checked, MADE)).toMatch(/its first proof is not the signature the key store made$/);
            expect(whyNotSigned(signed(actions, [KEY, ...rest], [new Uint8Array(0), ...restProofs]), checked, MADE)).toMatch(/its first proof is not the signature the key store made$/);
            // A key claim, and the key store signed nothing; or signed twice:
            expect(whyNotSigned(good, checked, [])).toMatch(/the key store made 0 signature\(s\) for it, and its own claims are 1$/);
            expect(whyNotSigned(good, checked, [...MADE, ...MADE])).toMatch(/the key store made 2 signature\(s\) for it, and its own claims are 1$/);
        }
        // No key claim, and yet the key store signed something meanwhile:
        expect(whyNotSigned(signed(actions, [], []), await checkedWith([]), MADE)).toMatch(/the key store made 1 signature\(s\) for it, and its own claims are 0$/);
    });
    it("ZERO LEADING CLAIMS ONLY WITH NO EVIDENCE: an account that signs with no key sends no evidence (it would stand at claim 0)", async () => {
        const checked = await checkedWith(evidence);
        const [a, b] = asClaims(evidence);
        const [pa, pb] = [evidence[0].proof, evidence[1].proof];
        // Exactly the checked evidence, in order, and no key claim: refused, in words.
        expect(whyNotSigned(signed(actions, [a, b], [pa, pb]), checked, [])).toMatch(/evidence: this account signs with no key, .* sends no evidence through the host$/);
        expect(sameSigned(signed(actions, [a, b], [pa, pb]), checked, [])).toBe(false);
        expect(sameSigned(signed(actions, [a, b], [pa, pb]), checked, MADE)).toBe(false);
        // One piece alone:
        const one = await checkedWith([evidence[0]]);
        expect(sameSigned(signed(actions, [a], [pa]), one, [])).toBe(false);
        // The same account without evidence is signed as before.
        expect(sameSigned(signed(actions, [], []), await checkedWith([]), [])).toBe(true);
    });
    it("AN ACCOUNT THAT SIGNS ANOTHER WAY IS TOLD SO: a claim that is not a key's, or more than one claim of its own", async () => {
        const plain = await checkedWith([]);
        const passkey: PackedClaim = { service: n("verify-wa"), data: Uint8Array.of(1, 2, 3) };
        const cannot = /this account .*; the host signs for an account that signs with ONE key \(auth-sig, auth-recover\) or with none \(auth-any\), so this account cannot use an app's client plugin here$/;
        const notKey = whyNotSigned(signed(actions, [passkey], [SIGNATURE]), plain, MADE);
        expect(notKey).toMatch(/^the transaction about to be sent is not the one that was checked: this account signs with a claim that is not a key's/);
        expect(notKey).toMatch(cannot);
        const two = whyNotSigned(signed(actions, [KEY, { ...KEY, data: Uint8Array.of(3) }], [SIGNATURE, SIGNATURE]), plain, [...MADE, ...MADE]);
        expect(two).toMatch(/this account signs with 2 claims of its own/);
        expect(two).toMatch(cannot);
        // With evidence the count is of the claims BEFORE the checked evidence.
        const [a, b] = asClaims(evidence);
        expect(whyNotSigned(signed(actions, [KEY, passkey, a, b], [SIGNATURE, SIGNATURE, evidence[0].proof, evidence[1].proof]), await checkedWith(evidence), MADE)).toMatch(/signs with 2 claims of its own/);
    });
    it("NOT the one: evidence missing, added, reordered, of another verify service, with other bytes in a claim or a proof", async () => {
        const checked = await checkedWith(evidence);
        const [a, b] = asClaims(evidence);
        const [pa, pb] = [evidence[0].proof, evidence[1].proof];
        const cases: [string, PackedClaim[], Uint8Array[]][] = [
            ["one missing", [KEY, a], [SIGNATURE, pa]],
            ["all missing", [KEY], [SIGNATURE]],
            ["one added", [KEY, a, b, a], [SIGNATURE, pa, pb, pa]],
            ["reordered", [KEY, b, a], [SIGNATURE, pb, pa]],
            ["the proofs alone reordered", [KEY, a, b], [SIGNATURE, pb, pa]],
            ["another verify service", [KEY, { ...a, service: n("tokens") }, b], [SIGNATURE, pa, pb]],
            ["a claim's byte changed", [KEY, { ...a, data: Uint8Array.of(0) }, b], [SIGNATURE, pa, pb]],
            ["a claim made longer", [KEY, { ...a, data: Uint8Array.of(1, 0) }, b], [SIGNATURE, pa, pb]],
            ["a proof's byte changed", [KEY, a, b], [SIGNATURE, Uint8Array.of(2, 4), pb]],
            ["a proof emptied", [KEY, a, b], [SIGNATURE, pa, new Uint8Array(0)]],
            ["a proof without its claim", [KEY, a, b], [SIGNATURE, pa, pb, pa]],
            ["a claim without its proof", [KEY, a, b], [SIGNATURE, pa]],
            ["the evidence before the key's claim", [a, b, KEY], [pa, pb, SIGNATURE]],
            ["two key claims", [KEY, KEY, a, b], [SIGNATURE, SIGNATURE, pa, pb]],
            ["a key verifier's claim among the evidence", [KEY, a, b, KEY], [SIGNATURE, pa, pb, SIGNATURE]],
            ["no key claim, and a proof too many", [a, b], [SIGNATURE, pa, pb]],
            ["no key claim", [a, b], [pa, pb]],
            ["no key claim, reordered", [b, a], [pb, pa]],
            ["no key claim, one missing", [a], [pa]],
        ];
        for (const [what, claimList, proofs] of cases) {
            expect(sameSigned(signed(actions, claimList, proofs), checked, MADE), what).toBe(false);
            expect(sameSigned(signed(actions, claimList, proofs), checked, []), `${what} (nothing signed)`).toBe(false);
            expect(whyNotSigned(signed(actions, claimList, proofs), checked, MADE), what).toMatch(/^the transaction about to be sent is not the one that was checked: /);
        }
    });
    it("NOT the one: other actions, though the claims and proofs are the checked ones; and bytes that are no signed transaction", async () => {
        const checked = await checkedWith(evidence);
        const rest: [PackedClaim[], Uint8Array[]] = [[KEY, ...asClaims(evidence)], [SIGNATURE, evidence[0].proof, evidence[1].proof]];
        expect(sameSigned(signed([act("bridge", "deposit"), act("bridge", "more")], ...rest), checked, MADE)).toBe(false);
        expect(whyNotSigned(signed([act("bridge", "deposit", Uint8Array.of(1, 2, 4))], ...rest), checked, MADE)).toMatch(/its actions are not the checked actions$/);
        expect(sameSigned(Uint8Array.of(1, 2, 3), checked, MADE)).toBe(false);
        expect(sameSigned(new Uint8Array(0), checked, MADE)).toBe(false);
    });
    it("NOT the one: SUBJECTIVE DATA beside the checked transaction and proofs, though everything else is the checked one", async () => {
        const checked = await checkedWith(evidence);
        const transaction = packTransaction(actions.map((a) => ({ sender: "alice", ...a })), tapos, [KEY, ...asClaims(evidence)]);
        const proofs = [SIGNATURE, evidence[0].proof, evidence[1].proof];
        expect(sameSigned(packSignedTransaction(transaction, proofs), checked, MADE)).toBe(true);
        const Written = psio.record("SignedTransaction", { transaction: psio.bytes, proofs: psio.list(psio.bytes), subjectiveData: psio.optional(psio.list(psio.bytes)) });
        for (const subjectiveData of [[Uint8Array.of(7)], []]) {
            const bytes = Written.encodeChecked({ transaction, proofs, subjectiveData });
            expect(whyNotSigned(bytes, checked, MADE)).toBe("the transaction about to be sent is not the one that was checked: a signed transaction with subjective data");
        }
    });
    it("NOT the one: an outer record that is not in its one form (a slot written for the absent member), though it holds the checked transaction and proofs", async () => {
        const checked = await checkedWith([]);
        const good = signed(actions, [KEY], [SIGNATURE]);
        expect(sameSigned(good, checked, MADE)).toBe(true);
        const u32 = (v: number) => {
            const out = new Uint8Array(4);
            new DataView(out.buffer).setUint32(0, v, true);
            return out;
        };
        const at = (offset: number) => new DataView(good.buffer, good.byteOffset).getUint32(offset, true);
        const members = good.subarray(12);
        for (const absent of [0, 1, 12 + members.length]) {
            const bytes = Uint8Array.from([...u32(12), ...u32(at(4) + 4), ...u32(at(8) + 4), ...u32(absent), ...members]);
            expect(whyNotSigned(bytes, checked, MADE), `absent written as ${absent}`).toMatch(/not the one that was checked: not a packed signed transaction/);
        }
    });
    it("every key verifier's claim may be the first, when it is the key that signed", async () => {
        const checked = await checkedWith([]);
        for (const key of KEY_VERIFIERS) {
            const made = [{ key: Uint8Array.of(1), signature: SIGNATURE }];
            expect(sameSigned(signed(actions, [{ service: n(key), data: Uint8Array.of(1) }], [SIGNATURE]), checked, made), key).toBe(true);
            expect(sameSigned(signed(actions, [{ service: n(key), data: Uint8Array.of(2) }], [SIGNATURE]), checked, made), key).toBe(false);
        }
    });
});

describe("the host's list of an app's verify services (verifiers.ts; one rule with rust/clpsi/src/driver.rs)", () => {
    /** A package that installs every account it lists as a service. */
    const pkg = (owner: string, ...accounts: string[]) => ({ owner, accounts, services: accounts });
    /** A package that only NAMES accounts, as `ReservedNames` does: it installs no service. */
    const reserving = (owner: string, ...accounts: string[]) => ({ owner, accounts, services: [] as string[] });
    const owners = (o: Record<string, string>) => new Map(Object.entries(o));

    it("the app itself, always; with no owner, nothing else", () => {
        expect(allowedVerifiers("bridge", undefined, [pkg("root", "bridge", "bridgev")], owners({ bridgev: "root" }))).toEqual(["bridge"]);
        expect(allowedVerifiers("bridge", "root", [], owners({}))).toEqual(["bridge"]);
    });
    it("an account of a package that lists the app under the app's owner, whose owner NOW is that owner", () => {
        const packages = [pkg("root", "bridge", "bridgev", "r-bridge"), pkg("root", "tokens", "nft")];
        expect(allowedVerifiers("bridge", "root", packages, owners({ bridgev: "root", "r-bridge": "root", nft: "root" }))).toEqual(["bridge", "bridgev", "r-bridge"]);
    });
    it("not: a package installed by another account that lists the app (only the app's owner speaks for it)", () => {
        expect(allowedVerifiers("bridge", "root", [pkg("mallory", "bridge", "evil")], owners({ evil: "root" }))).toEqual(["bridge"]);
    });
    it("not: an account that changed owner since the package was installed, or that has no owner", () => {
        const packages = [pkg("root", "bridge", "bridgev", "sold", "free")];
        expect(allowedVerifiers("bridge", "root", packages, owners({ bridgev: "root", sold: "mallory" }))).toEqual(["bridge", "bridgev"]);
    });
    it("never a key verifier, whatever a package lists; not even as the app", () => {
        const packages = [pkg("root", "bridge", ...KEY_VERIFIERS)];
        expect(allowedVerifiers("bridge", "root", packages, owners(Object.fromEntries(KEY_VERIFIERS.map((k) => [k, "root"]))))).toEqual(["bridge"]);
        expect(allowedVerifiers("verify-sig", "root", [], owners({}))).toEqual([]);
    });
    it("A PACKAGE THAT ONLY RESERVES NAMES is not the package that installed the app (#2461): relay may name verify-rly, bridge may not, a name that sorts last is found, a key verifier is still refused", () => {
        // The chain as DevDefault makes it: one owner, the real packages, and a package that NAMES a thousand
        // accounts, every app and every verifier among them, and installs none of them.
        const filler = Array.from({ length: 1000 }, (_, i) => `a${String(i).padStart(4, "0")}`);
        const reserved = [...filler, "relay", "verify-rly", "relay+1", "bridge", "r-bridge", "tokens", "zz-last", "verify-zz", "verify-sig"];
        const installed = [reserving("root", ...reserved), pkg("root", "relay", "verify-rly", "relay+1"), pkg("root", "bridge", "r-bridge"), pkg("root", "zz-last", "verify-zz")];
        const now = owners(Object.fromEntries(reserved.map((name) => [name, "root"])));
        expect(allowedVerifiers("relay", "root", installed, now)).toEqual(["relay", "relay+1", "verify-rly"]);
        // One package of its owner NAMES both: that makes them nothing to each other.
        expect(allowedVerifiers("bridge", "root", installed, now)).toEqual(["bridge", "r-bridge"]);
        expect(allowedVerifiers("zz-last", "root", installed, now)).toEqual(["verify-zz", "zz-last"]);
        // An account only the reserving package names has no package: itself.
        expect(allowedVerifiers("tokens", "root", installed, now)).toEqual(["tokens"]);
        // The reserving package alone gives nothing, in whichever order the chain lists it.
        expect(allowedVerifiers("relay", "root", installed.slice(0, 1), now)).toEqual(["relay"]);
        expect(allowedVerifiers("relay", "root", [...installed].reverse(), now)).toEqual(["relay", "relay+1", "verify-rly"]);
        // A key verifier, though a real package installs it beside the app.
        expect(allowedVerifiers("relay", "root", [pkg("root", "relay", "verify-rly", "verify-sig", "verify-k1")], now)).toEqual(["relay", "verify-rly"]);
        // A service the package says it installs but does not list among its accounts is not taken;
        // and the app itself must be INSTALLED by the package, not only named by it.
        expect(allowedVerifiers("relay", "root", [{ owner: "root", accounts: ["relay"], services: ["relay", "verify-rly"] }], now)).toEqual(["relay"]);
        expect(allowedVerifiers("relay", "root", [{ owner: "root", accounts: ["relay", "verify-rly"], services: ["verify-rly"] }], now)).toEqual(["relay"]);
    });
    it("NOTHING IS CUT: every service of the package is read, whatever its name; more than a client reads is a refusal with words", () => {
        const names = Array.from({ length: MAX_PACKAGE_SERVICES + 1 }, (_, i) => `v${String(i).padStart(3, "0")}`);
        const services = packageServices("bridge", "root", [pkg("root", "bridge", ...[...names].reverse())]);
        expect(services).toEqual(names);
        expect(tooManyServices("bridge", services)).toBe("the package of bridge installs 65 services beside it, more than the 64 a client reads: no verify service is taken to be bridge's");
        expect(tooManyServices("bridge", services.slice(0, MAX_PACKAGE_SERVICES))).toBeUndefined();
        const allowed = allowedVerifiers("bridge", "root", [pkg("root", "bridge", ...names.slice(1))], owners(Object.fromEntries(names.map((v) => [v, "root"]))));
        expect(allowed).toHaveLength(MAX_PACKAGE_SERVICES + 1);
        expect(allowed).toContain("v064");
    });

    it("THE TERMINAL'S CASES, one for one (rust/clpsi/src/driver.rs, `an_apps_verify_services_are_its_own_account_and_its_owners_package_with_it_owned_by_that_owner_now` and `the_accounts_whose_owners_are_read_are_bounded`): the same tables, the same answers", () => {
        const installed = [
            pkg("root", "tokens", "r-tokens"),
            pkg("bridgeco", "ethbridge", "r-ethbridge", "ethrelay", "verify-eth"),
            // Anybody may record a package under their OWN name that lists somebody else's app beside a verify service of theirs.
            pkg("mallory", "ethbridge", "verify-evil"),
            // A package of the app's owner that does not list the app.
            pkg("bridgeco", "btcbridge", "verify-btc"),
            // A package that lists a key verifier with the app.
            pkg("bridgeco", "ethbridge", "verify-sig", "verify-k1"),
        ];
        const now = owners({
            ethbridge: "bridgeco",
            "r-ethbridge": "bridgeco",
            ethrelay: "bridgeco",
            "verify-eth": "bridgeco",
            "verify-evil": "mallory",
            "verify-btc": "bridgeco",
            "verify-sig": "bridgeco",
            "verify-k1": "bridgeco",
        });
        expect(allowedVerifiers("ethbridge", "bridgeco", installed, now)).toEqual(["ethbridge", "ethrelay", "r-ethbridge", "verify-eth"]);
        // An app the chain names no owner for, or one no package lists: itself alone.
        expect(allowedVerifiers("ethbridge", undefined, installed, now)).toEqual(["ethbridge"]);
        expect(allowedVerifiers("shop", "bridgeco", installed, now)).toEqual(["shop"]);
        // An owner who is not the package's: nothing of that package.
        expect(allowedVerifiers("ethbridge", "mallory", installed, now)).toEqual(["ethbridge", "verify-evil"]);
        // An app that IS a key verifier does not get to name itself.
        expect(allowedVerifiers("verify-sig", "root", [], owners({}))).toEqual([]);
        // An account that has another owner NOW is not the app's any more...
        expect(allowedVerifiers("ethbridge", "bridgeco", installed, owners({ "r-ethbridge": "bridgeco", ethrelay: "bridgeco", "verify-eth": "mallory" }))).toEqual(["ethbridge", "ethrelay", "r-ethbridge"]);
        // ...nor one the chain names no owner for...
        expect(allowedVerifiers("ethbridge", "bridgeco", installed, owners({ ethrelay: "bridgeco" }))).toEqual(["ethbridge", "ethrelay"]);
        // ...and with no owners read at all, only the app itself is left.
        expect(allowedVerifiers("ethbridge", "bridgeco", installed, owners({}))).toEqual(["ethbridge"]);
        // An owner read for an account the package does not list gives nothing.
        expect(allowedVerifiers("ethbridge", "bridgeco", installed, owners({ "verify-btc": "bridgeco", tokens: "bridgeco" }))).toEqual(["ethbridge"]);

        expect(packageServices("ethbridge", "bridgeco", [pkg("bridgeco", "ethbridge", "verify-eth")])).toEqual(["verify-eth"]);
    });

    /**
     * A node that answers the requests from tables; every request is recorded. `auth`: an account's auth service
     * (absent: `auth-delg`, when it has an owner's row or is listed; an account named there with "" does not exist).
     */
    const node = (world: { owner: Record<string, string>; auth?: Record<string, string>; pages: { owner: string; accounts: string[]; services: string[] }[][] }, asked: [string, string][] = []) => {
        const ask = async (service: string, query: string) => {
            asked.push([service, query]);
            if (service === "auth-delg") {
                const data: Record<string, unknown> = {};
                for (const m of query.matchAll(/(?:(\w+): )?owner\(account: "([^"]+)"\)/g)) data[m[1] ?? "owner"] = world.owner[m[2]] ? { owner: world.owner[m[2]] } : null;
                return JSON.stringify({ data });
            }
            if (service === "accounts") {
                const data: Record<string, unknown> = {};
                for (const m of query.matchAll(/(?:(\w+): )?getAccount\(accountName: "([^"]+)"\)/g)) {
                    const auth = world.auth?.[m[2]] ?? "auth-delg";
                    data[m[1] ?? "getAccount"] = auth === "" ? null : { authService: auth };
                }
                return JSON.stringify({ data });
            }
            const after = /after: "(\d+)"/.exec(query)?.[1];
            const index = after ? Number(after) : 0;
            return JSON.stringify({
                data: { installed: { edges: world.pages[index].map((p) => ({ node: p })), pageInfo: { hasNextPage: index + 1 < world.pages.length, endCursor: String(index + 1) } } },
            });
        };
        return { ask, asked };
    };

    it("reads the app's auth service and owner, the installed packages until the app's is found, then the auth services and the owners now in ONE request each", async () => {
        const { ask, asked } = node({
            owner: { bridge: "root", bridgev: "root", sold: "mallory" },
            pages: [[pkg("root", "tokens")], [pkg("root", "bridge", "bridgev", "sold")], [pkg("root", "never-read")]],
        });
        expect(await readVerifiers("bridge", ask)).toEqual(["bridge", "bridgev"]);
        expect(asked.map(([service]) => service)).toEqual(["accounts", "auth-delg", "packages", "packages", "accounts", "auth-delg"]);
        expect(asked[0][1]).toBe('query { getAccount(accountName: "bridge") { authService } }');
        expect(asked[1][1]).toBe('query { owner(account: "bridge") { owner } }');
        expect(asked[4][1]).toBe('query { a0: getAccount(accountName: "bridgev") { authService } a1: getAccount(accountName: "sold") { authService } }');
        expect(asked[5][1]).toBe('query { a0: owner(account: "bridgev") { owner } a1: owner(account: "sold") { owner } }');
    });
    it("a package that only NAMES the app is read past: the pages go on until one INSTALLS it, and only that one's services are asked about (#2461)", async () => {
        const reserved = ["bridge", "bridgev", "relay", "verify-rly", ...Array.from({ length: 200 }, (_, i) => `n${i}`)];
        const { ask, asked } = node({
            owner: Object.fromEntries(reserved.map((name) => [name, "root"])),
            pages: [[reserving("root", ...reserved)], [pkg("root", "relay", "verify-rly")], [pkg("root", "bridge", "bridgev")], [pkg("root", "never-read")]],
        });
        expect(await readVerifiers("bridge", ask)).toEqual(["bridge", "bridgev"]);
        expect(asked.map(([service]) => service)).toEqual(["accounts", "auth-delg", "packages", "packages", "packages", "accounts", "auth-delg"]);
        expect(asked[2][1]).toContain("node { owner accounts services }");
        // Two hundred reserved names, and one account is asked about: the one the app's own package installs.
        expect(asked[5][1]).toBe('query { a0: getAccount(accountName: "bridgev") { authService } }');
        // Relay, on the same chain: its own verifier, and not bridge's.
        expect(await readVerifiers("relay", node({ owner: Object.fromEntries(reserved.map((name) => [name, "root"])), pages: [[reserving("root", ...reserved), pkg("root", "relay", "verify-rly"), pkg("root", "bridge", "bridgev")]] }).ask)).toEqual(["relay", "verify-rly"]);
        // Only the reserving package: the app may name itself.
        expect(await readVerifiers("bridge", node({ owner: { bridge: "root", bridgev: "root" }, pages: [[reserving("root", ...reserved)]] }).ask)).toEqual(["bridge"]);
    });
    it("a package that installs more services than a client reads gives NO list (every evidence is refused), not a shortened one", async () => {
        const many = Array.from({ length: MAX_PACKAGE_SERVICES + 1 }, (_, i) => `s${String(i).padStart(3, "0")}`);
        const world = (services: string[]) => node({ owner: Object.fromEntries(["bridge", ...services].map((name) => [name, "root"])), pages: [[pkg("root", "bridge", ...services)]] });
        const over = world(many);
        expect(await readVerifiers("bridge", over.ask)).toBeUndefined();
        // (Nothing was asked about any of them.)
        expect(over.asked.map(([service]) => service)).toEqual(["accounts", "auth-delg", "packages"]);
        expect(await readVerifiers("bridge", world(many.slice(0, MAX_PACKAGE_SERVICES)).ask)).toHaveLength(MAX_PACKAGE_SERVICES + 1);
    });
    it("an app with no owner may name itself, and nothing more is asked", async () => {
        const { ask, asked } = node({ owner: {}, pages: [[pkg("root", "bridge", "bridgev")]] });
        expect(await readVerifiers("bridge", ask)).toEqual(["bridge"]);
        expect(asked.map(([service]) => service)).toEqual(["accounts", "auth-delg"]);
    });
    it("OWNED NOW needs the AUTH SERVICE: an account that left auth-delg keeps its old owner row, and the row then proves nothing", async () => {
        const world = {
            owner: { bridge: "root", bridgev: "root", moved: "root", gone: "root" },
            pages: [[pkg("root", "bridge", "bridgev", "moved", "gone")]],
        };
        // With every account still under auth-delg, all three are the app's.
        expect(await readVerifiers("bridge", node(world).ask)).toEqual(["bridge", "bridgev", "gone", "moved"]);
        // `moved` now signs with a key of its own (auth-sig); `gone` is no account: their rows still name root, and neither is allowed.
        expect(await readVerifiers("bridge", node({ ...world, auth: { moved: "auth-sig", gone: "" } }).ask)).toEqual(["bridge", "bridgev"]);
        // Any auth service that is not auth-delg: auth-any, a service of the owner's own making.
        for (const auth of ["auth-any", "auth-recover", "auth-dyn", "root"]) expect(await readVerifiers("bridge", node({ ...world, auth: { bridgev: auth, moved: auth, gone: auth } }).ask)).toEqual(["bridge"]);
    });
    it("the APP ITSELF under another auth service has no owner here: it names itself alone, and its old row is not even read", async () => {
        const { ask, asked } = node({
            owner: { bridge: "root", bridgev: "root" },
            auth: { bridge: "auth-sig" },
            pages: [[pkg("root", "bridge", "bridgev")]],
        });
        expect(await readVerifiers("bridge", ask)).toEqual(["bridge"]);
        expect(asked.map(([service]) => service)).toEqual(["accounts"]);
        // An app that is no account at all: the same (itself; the broker and the chain refuse what it sends).
        expect(await readVerifiers("bridge", node({ owner: { bridge: "root" }, auth: { bridge: "" }, pages: [[pkg("root", "bridge", "bridgev")]] }).ask)).toEqual(["bridge"]);
    });
    it("a list that could not be read is NOT a list: no answer, a refusal, text that is not JSON, a name that is no account's", async () => {
        expect(await readVerifiers("bridge", async () => undefined)).toBeUndefined();
        expect(await readVerifiers("bridge", async () => JSON.stringify({ errors: [{ message: "no" }] }))).toBeUndefined();
        expect(await readVerifiers("bridge", async () => "<html>")).toBeUndefined();
        expect(
            await readVerifiers("bridge", async () => {
                throw new Error("offline");
            }),
        ).toBeUndefined();
        const asked: string[] = [];
        expect(await readVerifiers('x") { owner } evil: owner(account: "y', async (_s, q) => (asked.push(q), undefined))).toBeUndefined();
        expect(asked).toEqual([]);
        // The auth service and the owner were read, the packages were not: still no list.
        const half = async (service: string) =>
            service === "accounts" ? JSON.stringify({ data: { getAccount: { authService: "auth-delg" } } }) : service === "auth-delg" ? JSON.stringify({ data: { owner: { owner: "root" } } }) : undefined;
        expect(await readVerifiers("bridge", half)).toBeUndefined();
        // The auth services of the package's accounts could not be read (the owners could): no list, not "everything but".
        const { ask } = node({ owner: { bridge: "root", bridgev: "root" }, pages: [[pkg("root", "bridge", "bridgev")]] });
        const noAuth = async (service: string, query: string) => (service === "accounts" && query.includes("a0:") ? undefined : ask(service, query));
        expect(await readVerifiers("bridge", noAuth)).toBeUndefined();
        // And `accounts` not answering about the app itself: no list.
        expect(await readVerifiers("bridge", async (service, query) => (service === "accounts" ? undefined : ask(service, query)))).toBeUndefined();
    });
    it("a name the chain lists that is not an account's is not put into a query (and so is not allowed)", async () => {
        const { ask, asked } = node({ owner: { bridge: "root", bridgev: "root" }, pages: [[pkg("root", "bridge", "bridgev", 'x") { owner } }')]] });
        expect(await readVerifiers("bridge", ask)).toEqual(["bridge", "bridgev"]);
        expect(asked.at(-2)![1]).toBe('query { a0: getAccount(accountName: "bridgev") { authService } }');
        expect(asked.at(-1)![1]).toBe('query { a0: owner(account: "bridgev") { owner } }');
    });
    // AN ACCOUNT'S NAME IS WHAT THE TREE'S SHARED RULE SAYS (gofractally/psibase#2845): 1 to 24 characters. The name put
    // into a query was held to twenty.
    for (const app of ["app-of-21-characters0", "a-name-of-24-characters0"])
        it(`AN APP WHOSE NAME IS ${app.length} CHARACTERS GOT NO VERIFIER LIST (every evidence its plugin attached was refused): it gets its list, and a verify service with a name that long is asked about and allowed`, async () => {
            // (A verify service of the longest name, and one whose name begins with a digit: accounts, not apps.)
            const verifier = "verify-of-24-characters0";
            const { ask, asked } = node({ owner: { [app]: "root", [verifier]: "root", "4verify": "root" }, pages: [[pkg("root", app, verifier, "4verify")]] });
            expect(await readVerifiers(app, ask)).toEqual(["4verify", app, verifier]);
            expect(asked[0][1]).toBe(`query { getAccount(accountName: "${app}") { authService } }`);
            expect(asked.at(-1)![1]).toBe(`query { a0: owner(account: "4verify") { owner } a1: owner(account: "${verifier}") { owner } }`);
        });
    it("what is no account's name was put into a query: a hyphen at its end, two together, a sub-account's number that is none (0, a leading zero, more than 255); nor is one of more than 24 characters or the text of a number; a name with a sub-account's number is asked about, as before", async () => {
        const world = { owner: { bridge: "root", bridgev: "root", "bridgev+7": "root", "bridgev+255": "root" } };
        const not = ["bridgev-", "bridge--v", "bridgev+0", "bridgev+07", "bridgev+256", "bridgev+", "+7", "bridgev+7+7", "a-name-of-25-characters00", "#nxrm5mstz3saa"];
        const { ask, asked } = node({ ...world, pages: [[pkg("root", "bridge", "bridgev", "bridgev+7", "bridgev+255", ...not)]] });
        expect(await readVerifiers("bridge", ask)).toEqual(["bridge", "bridgev", "bridgev+255", "bridgev+7"]);
        expect(asked.at(-1)![1]).toBe('query { a0: owner(account: "bridgev") { owner } a1: owner(account: "bridgev+255") { owner } a2: owner(account: "bridgev+7") { owner } }');
        // (And an app so named gets no list, with nothing asked.)
        const none: [string, string][] = [];
        for (const app of [...not, ""]) await readVerifiers(app, async (_s, q) => (none.push([app, q]), undefined));
        expect(none).toEqual([]);
    });
});
