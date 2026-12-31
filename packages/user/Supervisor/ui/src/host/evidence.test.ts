// EVIDENCE in a client plugin's transaction, on the browser host's side:
// the check before signing (consent.ts, EVIDENCE), what leaves compared
// with what was checked (`sameSigned`), and the host's list of an app's
// verify services (verifiers.ts). The rules are the design page's
// ("Evidence in a transaction") and the terminal driver's.
import { describe, expect, it, vi } from "vitest";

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
import { type PackedClaim, accountNumber, claimsOf, packSignedTransaction, packTransaction, signedOf } from "./transaction";
import { type ClaimsNamed, byNumber, claimsNamed, named, pageNamed } from "../test/named";
import { accountName, accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import * as psio from "../../../../../../external/psio/js/src/index";
import { hashText } from "../stored-checker";
import { MAX_PACKAGE_SERVICES, allowedVerifiers, packageServices, readVerifiers, tooManyServices } from "./verifiers";

const n = (name: string) => accountNumber(name)!;
type Act = { service: string; method: string; data: Uint8Array };
const act = (service: string, method = "act", data: Uint8Array = Uint8Array.of(1, 2, 3)): Act => ({ service, method, data });
/** The NUMBER of an account a test writes by name (`app`, or `app+255` for its validator). A text that is no account's is the number of none. */
const numberOf = (name: string): bigint => accountNumberFromString(name);
/** A piece a test writes by name, AS THE HOST HOLDS IT: the verify service and who attached the piece, each by its number. */
const piece = (verifyService = "bridgev", claim: Uint8Array = Uint8Array.of(7, 7), proof: Uint8Array = Uint8Array.of(9, 9, 9), by = "bridge"): Evidence => ({
    verifyService: numberOf(verifyService),
    claim,
    proof,
    by: numberOf(by),
});

/** A HASH MADE UP FOR THESE TESTS of a 64-bit number: the number's bytes, least significant first, four times over. */
const hashOf = (number: bigint): Uint8Array => {
    const out = new Uint8Array(32);
    const view = new DataView(out.buffer);
    for (let at = 0; at < 32; at += 8) view.setBigUint64(at, BigInt.asUintN(64, number), true);
    return out;
};
/** The same hash but for its LAST byte, which is `by` more: another hash, whose first 31 bytes are the same. */
const butTheLast = (hash: Uint8Array, by = 1): Uint8Array => Uint8Array.of(...hash.subarray(0, 31), (hash[31]! + by) & 0xff);
/** Another hash with the same FIRST EIGHT bytes, and every byte after them another. */
const sameAtItsBeginning = (hash: Uint8Array): Uint8Array => Uint8Array.of(...hash.subarray(0, 8), ...hash.subarray(8).map((byte) => byte ^ 0xff));
/** An account's NUMBER written where a hash would stand: its bytes, least significant first, then zero bytes up to 32. */
const numberInAHash = (number: bigint): Uint8Array => {
    const out = new Uint8Array(32);
    new DataView(out.buffer).setBigUint64(0, number, true);
    return out;
};
/**
 * THE HASHES A KEY'S CLAIM MAY CARRY in these tests (./key-ids.ts), each all 32 bytes: one that the network's list of
 * key checkers holds now, and one that only the sender's own record holds beside a key. As a set they are their text.
 */
const HASH_LISTED = hashOf(0x2151c796bb4ba493n);
const HASH_RECORDED = hashOf(0x725b21ef4e9ea798n);
const KEY_HASHES: readonly string[] = [HASH_LISTED, HASH_RECORDED].map(hashText);
/**
 * THE HASH OF THE CODE EACH ACCOUNT OF THESE TESTS HOLDS, as the check's reader gives it (./key-ids.ts
 * `readCodeHash`): what a claim of evidence carries. Never made of the account's own number, and none of `KEY_HASHES`.
 */
const codeOf = (name: string) => hashOf(~accountNumberFromString(name));

/**
 * A browser where alice is entered at every app; the host's list for the bridge is itself and `bridgev`; the hashes a
 * key's claim may carry are `keyHashes` ("none": this place reads none); the code an account holds has the hash
 * `codeHash` answers ("none": this place cannot read which code an account holds).
 */
const stores = (
    list: Record<string, string[] | undefined> | "none" | "throws" = { bridge: ["bridge", "bridgev"] },
    asked: string[] = [],
    keyHashes: ((user: string) => readonly string[]) | "none" = () => KEY_HASHES,
    codeHash: ((account: string) => Uint8Array) | "none" = codeOf,
): ConsentStores => ({
    enteredAs: async () => "alice",
    ...(keyHashes === "none" ? {} : { keyHashes: async (user: string) => keyHashes(user) }),
    ...(codeHash === "none" ? {} : { codeHash: async (account: string) => codeHash(account) }),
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
// (Written by name; handed to the check as it holds them, each account a number: ../test/named.ts.)
const claims = (change: Partial<ClaimsNamed> = {}): Claims => claimsNamed({ user: "alice", page: "bridge", opener: "bridge", under: undefined, confirm: false, ...change });
const packed = (actions: Act[]) => packTransaction(named(actions.map((a) => ({ sender: "alice", ...a }))));
const check = async (actions: Act[], change: Partial<ClaimsNamed> = {}, s: ConsentStores = stores()) => {
    const result = await checkHostTransaction(packed(actions), claims(change), s);
    return result.ok ? result.checked : result.why;
};
const why = async (...args: Parameters<typeof check>) => {
    const result = await check(...args);
    return typeof result === "string" ? result : "SIGNED";
};

describe("EVIDENCE: carried by the app's own transaction, with verify services the HOST lists", () => {
    it("is checked: the app's own actions, a verify service on the host's list; the answer is exactly the claims and proofs to carry, in order, EACH CLAIM WITH THE HASH OF THE CODE ITS ACCOUNT HOLDS, which the host read", async () => {
        const evidence = [piece("bridgev", Uint8Array.of(1), Uint8Array.of(2, 3)), piece("bridge", Uint8Array.of(4, 5), new Uint8Array(0))];
        const checked = (await check([act("bridge", "deposit")], { evidence })) as Checked;
        expect(checked.branch).toBe("own");
        expect(checked.evidence).toEqual([
            { verifyService: numberOf("bridgev"), claim: { verifier: codeOf("bridgev"), data: Uint8Array.of(1) }, proof: Uint8Array.of(2, 3) },
            { verifyService: numberOf("bridge"), claim: { verifier: codeOf("bridge"), data: Uint8Array.of(4, 5) }, proof: new Uint8Array(0) },
        ]);
    });
    it("what was checked is a copy: bytes the caller changes afterwards are not what is compared", async () => {
        const evidence = [piece()];
        const checked = (await check([act("bridge")], { evidence })) as Checked;
        evidence[0].claim[0] = 0xff;
        evidence[0].proof[0] = 0xff;
        expect(checked.evidence[0]).toEqual({ verifyService: numberOf("bridgev"), claim: { verifier: codeOf("bridgev"), data: Uint8Array.of(7, 7) }, proof: Uint8Array.of(9, 9, 9) });
    });
    /** A place where `bridgev` holds the code of this hash, and every other account its own. */
    const copyOf = (hash: Uint8Array) => stores(undefined, [], undefined, (account) => (account === "bridgev" ? hash : codeOf(account)));
    it("EVIDENCE NEVER NAMES A KEY CHECKER, BY THE HASH OF ITS CODE: an account that holds a copy of a key checker's code is refused, for the code a checker account holds today and for the hash the sender's record holds beside a key, wherever the piece stands", async () => {
        const refused: string[] = [];
        for (const hash of [HASH_LISTED, HASH_RECORDED]) for (const evidence of [[piece("bridgev")], [piece("bridge"), piece("bridgev")]]) refused.push(await why([act("bridge")], { evidence }, copyOf(hash)));
        expect(refused).toEqual(new Array(4).fill("evidence: bridgev holds code that checks a key: a key's checker checks signatures, not evidence"));
    });
    it("A HASH IS COMPARED WHOLE: an account whose code's hash differs from a key checker's in its last byte only, or shares only its first eight bytes, holds other code, and its evidence is signed with that hash", async () => {
        for (const near of [butTheLast(HASH_LISTED), sameAtItsBeginning(HASH_LISTED), butTheLast(HASH_RECORDED), sameAtItsBeginning(HASH_RECORDED)]) {
            const checked = await check([act("bridge")], { evidence: [piece("bridgev")] }, copyOf(near));
            expect(typeof checked === "string" ? checked : checked.evidence.map((e) => hashText(e.claim.verifier)), hashText(near)).toEqual([hashText(near)]);
        }
    });
    it("THE HASH IS READ BY EVERY CHECK AND NEVER KEPT: each account once in a check, and again in the next, whose claim carries what the account holds then", async () => {
        const asked: string[] = [];
        let held = 1;
        const reading = stores(undefined, [], undefined, (account) => (asked.push(account), butTheLast(codeOf(account), held)));
        const evidence = [piece("bridgev"), piece("bridge"), piece("bridgev")];
        const first = (await check([act("bridge")], { evidence }, reading)) as Checked;
        held = 2;
        const second = (await check([act("bridge")], { evidence }, reading)) as Checked;
        expect([asked, first.evidence.map((e) => hashText(e.claim.verifier)), second.evidence.map((e) => hashText(e.claim.verifier))]).toEqual([
            ["bridgev", "bridge", "bridgev", "bridge"],
            [butTheLast(codeOf("bridgev"), 1), butTheLast(codeOf("bridge"), 1), butTheLast(codeOf("bridgev"), 1)].map(hashText),
            [butTheLast(codeOf("bridgev"), 2), butTheLast(codeOf("bridge"), 2), butTheLast(codeOf("bridgev"), 2)].map(hashText),
        ]);
    });
    it("THE KEY HASHES ARE READ ONCE BY A CHECK THAT CARRIES EVIDENCE: the set no evidence may carry is the set the check answers with", async () => {
        const users: string[] = [];
        let reading = 0;
        // (A reading that answers otherwise each time it is made: read twice, the piece would be held to another set than the door is.)
        const checked = (await check([act("bridge")], { evidence: [piece()] }, stores(undefined, [], (user) => (users.push(user), [hashText(butTheLast(HASH_LISTED, reading++))])))) as Checked;
        expect([users, checked.keyHashes]).toEqual([["alice"], [hashText(HASH_LISTED)]]);
    });
    it("WHERE THE CODE COULD NOT BE READ, OR THE ACCOUNT HOLDS NONE, the evidence is refused in the reader's words; a place that reads the key hashes and cannot read code refuses every evidence", async () => {
        const failing = stores(undefined, [], undefined, (account) => {
            throw new Error(`${account} holds no code`);
        });
        expect([await why([act("bridge")], { evidence: [piece()] }, failing), await why([act("bridge")], { evidence: [piece()] }, stores(undefined, [], undefined, "none"))]).toEqual([
            "evidence: bridgev holds no code",
            "evidence: which code a verify service holds cannot be read here",
        ]);
    });
    it("THE ACCOUNT RULE COMES FIRST: no code is read for a piece the host's list refuses", async () => {
        const asked: string[] = [];
        const reading = stores(undefined, [], undefined, (account) => (asked.push(account), codeOf(account)));
        expect([await why([act("bridge")], { evidence: [piece("bridgev"), piece("tokens")] }, reading), asked]).toEqual(["evidence: tokens is not a verify service of bridge's", []]);
    });
    it("COPIED FIRST: what the caller changes WHILE the check waits (for the key store, for the chain's list) is neither tested nor answered", async () => {
        // The piece is a listed verify service's when the check begins; while the list is read it is made
        // another account's, with other bytes. What is tested against the list, and answered, is the copy.
        const evidence = [piece("bridgev", Uint8Array.of(7, 7), Uint8Array.of(9, 9, 9))];
        const during: ConsentStores = {
            ...stores(),
            verifiers: async () => {
                evidence[0].verifyService = numberOf("tokens");
                evidence[0].claim.fill(0xff);
                evidence[0].proof.fill(0xff);
                evidence.push(piece("verify-k1"));
                return ["bridge", "bridgev"];
            },
        };
        const checked = (await check([act("bridge")], { evidence }, during)) as Checked;
        expect(checked.evidence).toEqual([{ verifyService: numberOf("bridgev"), claim: { verifier: codeOf("bridgev"), data: Uint8Array.of(7, 7) }, proof: Uint8Array.of(9, 9, 9) }]);
        // The same while the key store is asked who is entered (the first thing awaited).
        const second = [piece("bridgev", Uint8Array.of(1), Uint8Array.of(2))];
        const earlier: ConsentStores = {
            ...stores(),
            enteredAs: async () => {
                second[0].verifyService = numberOf("tokens");
                second[0].claim[0] = 0xee;
                return "alice";
            },
        };
        expect(((await check([act("bridge")], { evidence: second }, earlier)) as Checked).evidence[0]).toMatchObject({ verifyService: numberOf("bridgev"), claim: { data: Uint8Array.of(1) } });
        // And a number that reads differently each time it is read is read once.
        let reads = 0;
        const shifty = { claim: Uint8Array.of(1), proof: Uint8Array.of(2), by: numberOf("bridge") } as Evidence;
        Object.defineProperty(shifty, "verifyService", { get: () => numberOf(reads++ === 0 ? "bridgev" : "verify-k1"), enumerable: true });
        expect(((await check([act("bridge")], { evidence: [shifty] })) as Checked).evidence[0].verifyService).toBe(numberOf("bridgev"));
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
        expect(checked.evidence.map((e) => e.verifyService)).toEqual(["verify-rly", "bridge", "relay"].map(numberOf));
        expect(checked.evidence[0]).toEqual({ verifyService: numberOf("verify-rly"), claim: { verifier: codeOf("verify-rly"), data: Uint8Array.of(3, 3) }, proof: Uint8Array.of(5) });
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
    it("ATTACHED: who attached a piece must be said BY NUMBER, and be an app this check can name: a number that spells an app's name, or the page's own app's. Otherwise it is refused, not taken as the page's", async () => {
        /** An app whose name is numbered by a hash: its number spells no name. */
        const HASHED = "an-app-with-a-long-name";
        // Each with the text of its number, where it is one: what the row is about.
        const not: [string, unknown][] = [
            ["not said", undefined],
            ["a name where a number belongs", "bridge"],
            ["", 0n],
            ["x-admin", numberOf("x-admin")],
            ["1bridge", numberOf("1bridge")],
            ["bridge+7", numberOf("bridge+7")],
            ["#", numberOf(HASHED)],
        ];
        const got: [string, string][] = [];
        for (const [, by] of not) {
            const said = typeof by === "bigint" ? accountName(by) : by === undefined ? "not said" : "a name where a number belongs";
            got.push([said.startsWith("#") ? "#" : said, await why([act("bridge")], { evidence: [{ ...piece("bridge"), by: by as bigint }] })]);
        }
        expect(got).toEqual(not.map(([said]) => [said, "evidence: who attached a piece is not said"]));
        // THE SAME HASHED NUMBER ON ITS OWN PAGE is the page's app, which the check names by the page's own name: its
        // list is asked for by that name, and its own piece is signed.
        const asked: string[] = [];
        const own = { page: HASHED, opener: HASHED, evidence: [piece(HASHED, Uint8Array.of(1), Uint8Array.of(2), HASHED)] };
        expect([await why([act(HASHED)], own, stores({ [HASHED]: [HASHED] }, asked)), asked]).toEqual(["SIGNED", [HASHED]]);
    });
    it("BESIDE A JOINED ACTION (gofractally/psibase#2463): relay's proof and the wallet's allowed transfer in the bridge's one transaction; each piece still held to its attacher's own list", async () => {
        const receive = [act("bridge", "receive"), act("tokens", "transfer")];
        const joined = [{ service: "tokens", how: "once" }];
        const checked = (await check(receive, { joined, evidence: [fromRelay()] }, stores(RELAY))) as Checked;
        expect(checked.branch).toBe("joined");
        expect(checked.actions.map((a) => a.service)).toEqual([n("bridge"), n("tokens")]);
        expect(checked.evidence).toEqual([{ verifyService: numberOf("verify-rly"), claim: { verifier: codeOf("verify-rly"), data: Uint8Array.of(3, 3) }, proof: Uint8Array.of(5) }]);
        // The piece's attacher joined with an action too: the same.
        expect(((await check([act("bridge"), act("relay", "deliver")], { joined: [{ service: "relay", how: "once" }], evidence: [fromRelay()] }, stores(RELAY))) as Checked).branch).toBe("joined");
        // What a piece is held to does not loosen: another app's verifier, the joined service's verifier named by another, a key verifier, no list.
        expect(await why(receive, { joined, evidence: [fromRelay("bridgev")] }, stores(RELAY))).toBe("evidence: bridgev is not a verify service of relay's");
        expect(await why(receive, { joined, evidence: [piece("tokens", Uint8Array.of(1), Uint8Array.of(1), "relay")] }, stores({ ...RELAY, tokens: ["tokens"] }))).toBe("evidence: tokens is not a verify service of relay's");
        expect(await why(receive, { joined, evidence: [fromRelay("verify-k1")] }, stores(RELAY))).toBe("evidence: a key verifier checks signatures, not evidence");
        expect(await why(receive, { joined, evidence: [fromRelay()] }, stores("none"))).toMatch(/^evidence: the network could not be asked/);
        // And the action beside it is held to ITS rule: without the wallet's word it is not signed, evidence or not.
        expect(await why(receive, { evidence: [fromRelay()] }, stores(RELAY))).toMatch(/an action of another service is not signed for a page of bridge/);
    });
    it("ATTACHED: the ACTIONS are judged as ever. With another app's action beside it, under a permission, or to be confirmed: refused", async () => {
        // The joiner also added its own action: not the page's own transaction.
        expect(await why([act("bridge"), act("relay", "deliver")], { evidence: [fromRelay()] }, stores(RELAY))).toMatch(/an action of another service is not signed for a page of bridge/);
        // Only relay's action, from bridge's page: not OWN either.
        expect(await why([act("relay", "deliver")], { evidence: [fromRelay()], opener: "relay" }, stores(RELAY))).toMatch(/an action of another service is not signed for a page of bridge/);
        expect(await why([act("bridge")], { confirm: true, evidence: [fromRelay()] }, stores(RELAY))).toMatch(/^evidence: .* it is not asked about$/);
        expect(await why([act("relay")], { under: "relay", evidence: [fromRelay()] }, stores(RELAY))).toBe("evidence: a transaction with evidence is not signed under a standing permission");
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
        // What is no number at all (a name handed where the record's number belongs) is no account.
        expect(await why([act("bridge")], { evidence: [{ ...piece(), verifyService: "bridgev" as unknown as bigint }] })).toBe("evidence: a verify service is not an account");
    });
    it("WHAT A PIECE MAY NAME, BY NUMBER (the broker's `valid_verifier`, the same sentence): an account or its sub-account 255, whose primary is the attaching app's own number or a number that spells an app's name. Anything else is refused THOUGH THE LIST HAS IT", async () => {
        /** An account whose name is numbered by a hash: its number spells no name. */
        const HASHED = "an-app-with-a-long-name";
        const notNamed = (text: string) => `evidence: ${JSON.stringify(text)} is not what a piece of evidence may name: an app's name, or an app's name and +255 (its validator)`;
        /** On bridge's own page, a piece of bridge's own plugin that names `service`; bridge's list holds that very account. */
        const namedByBridge = async (service: string) => why([act("bridge")], { evidence: [piece(service)] }, stores({ bridge: ["bridge", service] }));
        const rows: [string, string][] = [
            // A number that spells an app's name: the list decides, and it is listed.
            ["bridgev", "SIGNED"],
            // A text that is no account's is the number of none.
            ["Not An Account", notNamed("")],
            // Another sub-account than 255.
            ["bridge+1", notNamed("bridge+1")],
            ["bridge+254", notNamed("bridge+254")],
            // A PRIMARY NUMBERED BY A HASH that is not the attaching app's own: said by the text of its number.
            [HASHED, notNamed(accountName(numberOf(HASHED)))],
            [`${HASHED}+255`, notNamed(accountName(numberOf(`${HASHED}+255`)))],
            // An account whose name is no app's: a digit first, or `x-`; its sub-account 255 likewise.
            ["1bridge", notNamed("1bridge")],
            ["x-admin", notNamed("x-admin")],
            ["1bridge+255", notNamed("1bridge+255")],
            ["x-admin+255", notNamed("x-admin+255")],
        ];
        const got: [string, string][] = [];
        for (const [service] of rows) got.push([service, await namedByBridge(service)]);
        expect(got).toEqual(rows);
    });
    it("refused: a KEY VERIFIER, though the list names it", async () => {
        for (const key of KEY_VERIFIERS)
            expect(await why([act("bridge")], { evidence: [piece(key)] }, stores({ bridge: ["bridge", ...KEY_VERIFIERS] }))).toBe("evidence: a key verifier checks signatures, not evidence");
    });
    it("NOT REFUSED BY NAME: `verify-bls` checks no account's key (an app may prove a BLS signature as evidence); a piece that names it is held to the list and to the code it holds, as any account's", async () => {
        expect(await why([act("bridge")], { evidence: [piece("verify-bls")] }, stores({ bridge: ["bridge", "verify-bls"] }))).toBe("SIGNED");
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
    it("`checkSubmit` hands the broker's evidence to the check", async () => {
        const request = { actions: [act("bridge")].map(byNumber), confirm: false, under: undefined, opener: "bridge" };
        expect((await checkSubmit({ ...request, evidence: [piece()] }, pageNamed("bridge"), "alice", stores())).evidence).toHaveLength(1);
        await expect(checkSubmit({ ...request, evidence: [piece("tokens")] }, pageNamed("bridge"), "alice", stores())).rejects.toThrow(/tokens is not a verify service of bridge's/);
    });
});

describe("EVIDENCE BOUNDS: the contract's, checked again before signing", () => {
    const bytes = (length: number) => new Uint8Array(length);
    it("are the runtime's numbers (psibase_client_plugin::host)", () => {
        expect([MAX_EVIDENCE, MAX_PROOF, MAX_PROOFS_TOTAL, MAX_CLAIM]).toEqual([8, 1 << 20, 1 << 20, 64]);
        expect([...KEY_VERIFIERS]).toEqual([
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
        expect(evidenceOutOfBounds([{ ...piece(), claim: "07" as unknown as Uint8Array, proof: bytes(1) }])).toBe("a claim and a proof are bytes");
    });
    it("out of bounds is refused by the check, before the chain is asked for the list", async () => {
        const asked: string[] = [];
        expect(await why([act("bridge")], { evidence: Array.from({ length: 9 }, () => piece()) }, stores(undefined, asked))).toBe("evidence: a transaction carries at most 8 pieces of evidence");
        expect(await why([act("bridge")], { evidence: [piece("bridgev", bytes(0))] }, stores(undefined, asked))).toBe("evidence: a claim is 1 to 64 bytes");
        expect(await why([act("bridge")], { evidence: "all of it" as unknown as Evidence[] }, stores(undefined, asked))).toBe("the evidence is not a list");
        expect(asked).toEqual([]);
    });
});

describe("WHICH ACCOUNTS ARE A KEY'S CHECKERS IS THE ONE TABLE'S WORD (common-lib verifier.ts, `checkerAccounts`): the check and the host's list keep no list of their own", () => {
    const TABLE = "../../../../CommonApi/common/packages/common-lib/src/verifier";
    /** The check and the host's list, loaded anew over a table of `accounts`: as written, one that has an account more (`verify-new`) and has `verify-r1` not. */
    const overAnotherTable = async <T>(run: (consent: typeof import("./consent"), list: typeof import("./verifiers")) => Promise<T> | T, accounts = ["verify-k1", "verify-new"]): Promise<T> => {
        vi.resetModules();
        vi.doMock(TABLE, async (original) => ({ ...(await original<Record<string, unknown>>()), checkerAccounts: () => accounts }));
        try {
            return await run(await import("./consent"), await import("./verifiers"));
        } finally {
            vi.doUnmock(TABLE);
            vi.resetModules();
        }
    };
    it("EVERY ACCOUNT OF THE TABLE IS COMPARED BY ITS NUMBER, made when the check loads: over a table with a name whose number does not give the name back, or that gives no number, THE CHECK DOES NOT LOAD", async () => {
        const loads = async (accounts: string[]) =>
            overAnotherTable(() => "LOADED", accounts).catch((e: unknown) => (e as Error).message);
        // (A name of 24 characters is numbered by a hash, as every name that long is.)
        expect([await loads(["verify-k1", "verify-new"]), await loads(["verify-k1", "abcdefghijklmnopqrstuvwx"]), await loads(["verify-k1", "Not A Name"])]).toEqual([
            "LOADED",
            'host: "abcdefghijklmnopqrstuvwx" stands on a list and is not an account\'s spelled name',
            'host: "Not A Name" stands on a list and is not an account\'s spelled name',
        ]);
    });
    it("the check before signing: a piece that names an account the table has is refused by its name; one the table has not is held to the list and the code it holds, as any account's", async () => {
        const said = await overAnotherTable(async (consent) => {
            const whyOf = async (verifyService: string) => {
                const result = await consent.checkHostTransaction(packed([act("bridge")]), claims({ evidence: [piece(verifyService)] }), stores({ bridge: ["bridge", verifyService] }));
                return result.ok ? "SIGNED" : result.why;
            };
            return [await whyOf("verify-new"), await whyOf("verify-r1")];
        });
        expect(said).toEqual(["evidence: a key verifier checks signatures, not evidence", "SIGNED"]);
    });
    it("the host's list: of the accounts an app's package installs under its owner, the one the table has stays out and the one it has not is the app's to name", async () => {
        const installed = [{ owner: "root", accounts: ["bridge", "verify-new", "verify-r1"], services: ["bridge", "verify-new", "verify-r1"] }];
        const now = new Map([["verify-new", "root"], ["verify-r1", "root"]]);
        expect(await overAnotherTable((_consent, list) => list.allowedVerifiers("bridge", "root", installed, now))).toEqual(["bridge", "verify-r1"]);
    });
});

describe("THE SIGNER'S BOUNDS: what the browser's key store signs with is less than the contract allows (`signerOutOfBounds`)", () => {
    const bytes = (length: number) => new Uint8Array(length);
    const checkedOf = (list: [number, number][]): Checked["evidence"] => list.map(([claim, proof]) => ({ verifyService: numberOf("bridgev"), claim: { verifier: codeOf("bridgev"), data: bytes(claim) }, proof: bytes(proof) }));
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
    const tapos = { expiration: 1_800_000_000n, flags: 0, refBlockIndex: 3, claimBudget: 0x2000 };
    /** The key store's claim: it names a hash the list of key checkers holds (never an account's number). */
    const KEY: PackedClaim = { verifier: HASH_LISTED, data: Uint8Array.of(0xaa, 0xbb) };
    const SIGNATURE = Uint8Array.of(0x51, 0x67);
    /** What the key store did for this transaction: one signature, with that key. */
    const MADE = [{ key: KEY.data, signature: SIGNATURE }];
    const actions = [act("bridge", "deposit")];
    const evidence = [piece("bridgev", Uint8Array.of(1), Uint8Array.of(2, 3)), piece("bridge", Uint8Array.of(4, 5), Uint8Array.of(6))];
    /** The evidence as it leaves: each claim with the hash of the code its account holds, as the check read it. */
    const asClaims = (list: Evidence[]): PackedClaim[] => list.map((e) => ({ verifier: codeOf(accountName(e.verifyService)), data: e.claim }));
    const signed = (list: Act[], claimList: PackedClaim[], proofs: Uint8Array[]) =>
        packSignedTransaction(packTransaction(named(list.map((a) => ({ sender: "alice", ...a }))), tapos, claimList), proofs);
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
        expect(sameSigned(signed(actions, [{ verifier: codeOf("bridgev"), data: Uint8Array.of(1) }], [SIGNATURE]), checked, MADE)).toBe(false);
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
        const passkey: PackedClaim = { verifier: codeOf("verify-wa"), data: Uint8Array.of(1, 2, 3) };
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
            ["another account's code", [KEY, { ...a, verifier: codeOf("tokens") }, b], [SIGNATURE, pa, pb]],
            ["a hash that differs from the checked one in its last byte only", [KEY, { ...a, verifier: butTheLast(a.verifier) }, b], [SIGNATURE, pa, pb]],
            ["the verify service's ACCOUNT number, where the hash of its code was checked", [KEY, { ...a, verifier: numberInAHash(n("bridgev")) }, b], [SIGNATURE, pa, pb]],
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
        const transaction = packTransaction(named(actions.map((a) => ({ sender: "alice", ...a }))), tapos, [KEY, ...asClaims(evidence)]);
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
    it("A KEY'S CLAIM IS KNOWN BY THE HASH IT NAMES, WHOLE: a hash the list holds, or one the sender's record holds, may be the first claim, when it is the key that signed; a hash that differs from one of them in its last byte only, or shares only its first eight bytes, is not a key's", async () => {
        const checked = await checkedWith([]);
        const made = [{ key: Uint8Array.of(1), signature: SIGNATURE }];
        for (const hash of [HASH_LISTED, HASH_RECORDED]) {
            expect(whyNotSigned(signed(actions, [{ verifier: hash, data: Uint8Array.of(1) }], [SIGNATURE]), checked, made), hashText(hash)).toBeUndefined();
            expect(sameSigned(signed(actions, [{ verifier: hash, data: Uint8Array.of(2) }], [SIGNATURE]), checked, made), hashText(hash)).toBe(false);
        }
        // A hash neither reading holds: not a key's.
        for (const near of [butTheLast(HASH_LISTED), sameAtItsBeginning(HASH_LISTED), butTheLast(HASH_RECORDED), sameAtItsBeginning(HASH_RECORDED)])
            expect(whyNotSigned(signed(actions, [{ verifier: near, data: Uint8Array.of(1) }], [SIGNATURE]), checked, made), hashText(near)).toMatch(
                /this account signs with a claim that is not a key's \(the code it names checks no key on this network now, and is none that this account's record holds beside a key\)/,
            );
    });
    it("ONE CONVENTION: a claim that carries a key checker ACCOUNT's number where the hash stands (the number's bytes, then zero bytes) is not a key's claim, whichever account", async () => {
        const checked = await checkedWith([]);
        const made = [{ key: Uint8Array.of(1), signature: SIGNATURE }];
        for (const name of KEY_VERIFIERS)
            expect(whyNotSigned(signed(actions, [{ verifier: numberInAHash(n(name)), data: Uint8Array.of(1) }], [SIGNATURE]), checked, made), name).toMatch(/this account signs with a claim that is not a key's/);
    });
    it("EVIDENCE NEVER CARRIES A HASH A KEY'S CLAIM COULD CARRY: what leaves with one among its evidence is not sent, though it was checked so", async () => {
        const plain = await checkedWith([evidence[0]]);
        for (const hash of [HASH_LISTED, HASH_RECORDED]) {
            // (Checked evidence whose claim carries the hash, and exactly that leaving: held here on what leaves, whatever the check let through.)
            const checked: Checked = { ...plain, evidence: [{ ...plain.evidence[0], claim: { verifier: hash, data: evidence[0].claim } }] };
            const bytes = signed(actions, [KEY, { verifier: hash, data: evidence[0].claim }], [SIGNATURE, evidence[0].proof]);
            expect(whyNotSigned(bytes, checked, MADE), hashText(hash)).toBe("the transaction about to be sent is not the one that was checked: a claim that a key's claim could be stands among the evidence");
        }
    });
    it("THE HASHES ARE READ BY THE CHECK, EACH TIME, FOR THE SENDER: what the door holds a claim to is that check's reading, and nothing of the one before", async () => {
        let hashes: readonly string[] = [hashText(HASH_LISTED)];
        const users: string[] = [];
        const reading = stores(undefined, [], (user) => (users.push(user), hashes));
        const first = (await check(actions, {}, reading)) as Checked;
        hashes = [hashText(HASH_RECORDED)];
        const second = (await check(actions, {}, reading)) as Checked;
        expect([first.keyHashes, second.keyHashes, users]).toEqual([[hashText(HASH_LISTED)], [hashText(HASH_RECORDED)], ["alice", "alice"]]);
        const made = [{ key: Uint8Array.of(1), signature: SIGNATURE }];
        const claimOf = (hash: Uint8Array) => signed(actions, [{ verifier: hash, data: Uint8Array.of(1) }], [SIGNATURE]);
        // (Each claim against each check: taken by the check that read its hash, "not a key's" by the other.)
        const taken = ([hash, checked]: [Uint8Array, Checked]) => whyNotSigned(claimOf(hash), checked, made) ?? "taken";
        const notKey = expect.stringMatching(/signs with a claim that is not a key's/);
        expect(([[HASH_LISTED, first], [HASH_RECORDED, first], [HASH_LISTED, second], [HASH_RECORDED, second]] as [Uint8Array, Checked][]).map(taken)).toEqual(["taken", notKey, notKey, "taken"]);
    });
    it("WHERE THE HASHES COULD NOT BE READ NOTHING IS SIGNED: the check refuses in the reader's words", async () => {
        const failing = stores(undefined, [], () => {
            throw new Error("this network does not say which code checks a key");
        });
        expect(await why(actions, {}, failing)).toBe("this network does not say which code checks a key: nothing is signed");
    });
    it("A PLACE THAT READ NO HASHES sends nothing that carries a claim; a transaction with no claim (an account that signs with no key) leaves as before", async () => {
        const unread = (await check(actions, {}, stores(undefined, [], "none"))) as Checked;
        expect(unread.keyHashes).toBeUndefined();
        expect(whyNotSigned(signed(actions, [KEY], [SIGNATURE]), unread, MADE)).toBe("the transaction about to be sent is not the one that was checked: which code checks a key was not read where it was checked");
        expect(whyNotSigned(signed(actions, [], []), unread, [])).toBeUndefined();
    });
    it("A PLACE THAT READS NO HASHES decides evidence by the accounts alone and writes NO account's number where a hash would stand: its claims name no code (32 zero bytes)", async () => {
        const unread = (await check(actions, { evidence }, stores(undefined, [], "none"))) as Checked;
        expect(unread.evidence.map((e) => [e.verifyService, hashText(e.claim.verifier)])).toEqual([[numberOf("bridgev"), "00".repeat(32)], [numberOf("bridge"), "00".repeat(32)]]);
    });
});

describe("the host's list of an app's verify services (verifiers.ts; one rule with rust/psicl/src/driver.rs)", () => {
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
        expect(allowedVerifiers("verify-k1", "root", [], owners({}))).toEqual([]);
    });
    it("NOT BY NAME: `verify-bls` checks no account's key and stands in no table of key checkers; a package's `verify-bls` under the app's owner is the app's to name, as any account is", () => {
        expect(allowedVerifiers("bridge", "root", [pkg("root", "bridge", "verify-bls")], owners({ "verify-bls": "root" }))).toEqual(["bridge", "verify-bls"]);
    });
    it("A PACKAGE THAT ONLY RESERVES NAMES is not the package that installed the app (#2461): relay may name verify-rly, bridge may not, a name that sorts last is found, a key verifier is still refused", () => {
        // The chain as DevDefault makes it: one owner, the real packages, and a package that NAMES a thousand
        // accounts, every app and every verifier among them, and installs none of them.
        const filler = Array.from({ length: 1000 }, (_, i) => `a${String(i).padStart(4, "0")}`);
        const reserved = [...filler, "relay", "verify-rly", "relay+1", "bridge", "r-bridge", "tokens", "zz-last", "verify-zz", "verify-r1"];
        const installed = [reserving("root", ...reserved), pkg("root", "relay", "verify-rly", "relay+1"), pkg("root", "bridge", "r-bridge"), pkg("root", "zz-last", "verify-zz")];
        const now = owners(Object.fromEntries(reserved.map((name) => [name, "root"])));
        // (`relay+1`, which relay's package installs under relay's owner, is on no list: NO SUB-ACCOUNT COMES FROM A
        // PACKAGE'S WORD, gofractally/psibase#2954. The terminal's scene of this name drops it the same.)
        expect(allowedVerifiers("relay", "root", installed, now)).toEqual(["relay", "verify-rly"]);
        // One package of its owner NAMES both: that makes them nothing to each other.
        expect(allowedVerifiers("bridge", "root", installed, now)).toEqual(["bridge", "r-bridge"]);
        expect(allowedVerifiers("zz-last", "root", installed, now)).toEqual(["verify-zz", "zz-last"]);
        // An account only the reserving package names has no package: itself.
        expect(allowedVerifiers("tokens", "root", installed, now)).toEqual(["tokens"]);
        // The reserving package alone gives nothing, in whichever order the chain lists it.
        expect(allowedVerifiers("relay", "root", installed.slice(0, 1), now)).toEqual(["relay"]);
        expect(allowedVerifiers("relay", "root", [...installed].reverse(), now)).toEqual(["relay", "verify-rly"]);
        // A key verifier, though a real package installs it beside the app.
        expect(allowedVerifiers("relay", "root", [pkg("root", "relay", "verify-rly", "verify-r1", "verify-k1")], now)).toEqual(["relay", "verify-rly"]);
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

    it("THE TERMINAL'S CASES, one for one (rust/psicl/src/driver.rs, `an_apps_verify_services_are_its_own_account_and_its_owners_package_with_it_owned_by_that_owner_now` and `the_accounts_whose_owners_are_read_are_bounded`): the same tables, the same answers", () => {
        const installed = [
            pkg("root", "tokens", "r-tokens"),
            pkg("bridgeco", "ethbridge", "r-ethbridge", "ethrelay", "verify-eth"),
            // Anybody may record a package under their OWN name that lists somebody else's app beside a verify service of theirs.
            pkg("mallory", "ethbridge", "verify-evil"),
            // A package of the app's owner that does not list the app.
            pkg("bridgeco", "btcbridge", "verify-btc"),
            // A package that lists a key verifier with the app.
            pkg("bridgeco", "ethbridge", "verify-r1", "verify-k1"),
        ];
        const now = owners({
            ethbridge: "bridgeco",
            "r-ethbridge": "bridgeco",
            ethrelay: "bridgeco",
            "verify-eth": "bridgeco",
            "verify-evil": "mallory",
            "verify-btc": "bridgeco",
            "verify-r1": "bridgeco",
            "verify-k1": "bridgeco",
        });
        expect(allowedVerifiers("ethbridge", "bridgeco", installed, now)).toEqual(["ethbridge", "ethrelay", "r-ethbridge", "verify-eth"]);
        // An app the chain names no owner for, or one no package lists: itself alone.
        expect(allowedVerifiers("ethbridge", undefined, installed, now)).toEqual(["ethbridge"]);
        expect(allowedVerifiers("shop", "bridgeco", installed, now)).toEqual(["shop"]);
        // An owner who is not the package's: nothing of that package.
        expect(allowedVerifiers("ethbridge", "mallory", installed, now)).toEqual(["ethbridge", "verify-evil"]);
        // An app that IS a key verifier does not get to name itself.
        expect(allowedVerifiers("verify-k1", "root", [], owners({}))).toEqual([]);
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
     * A SUB-ACCOUNT (`name+N`) is an account only where `auth` names it. `code`: the code rows `setcode` has, by
     * account (absent: no row). The two are apart, as on a chain: `setcode` keeps a row for a number that is no
     * account's.
     */
    type World = {
        owner: Record<string, string>;
        auth?: Record<string, string>;
        code?: Record<string, { codeHash?: unknown; flags?: unknown }>;
        pages: { owner: string; accounts: string[]; services: string[] }[][];
    };
    const node = (world: World, asked: [string, string][] = []) => {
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
                    const auth = world.auth?.[m[2]] ?? (m[2].includes("+") ? "" : "auth-delg");
                    data[m[1] ?? "getAccount"] = auth === "" ? null : { authService: auth };
                }
                return JSON.stringify({ data });
            }
            if (service === "setcode") {
                const data: Record<string, unknown> = {};
                for (const m of query.matchAll(/(?:(\w+): )?code\(account: "([^"]+)"\)/g)) data[m[1] ?? "code"] = world.code?.[m[2]] ?? null;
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

    it("reads the app's auth service and owner, the installed packages until the app's is found, then the auth services and the owners now in ONE request each; and last, whether the app's own validator is an account", async () => {
        const { ask, asked } = node({
            owner: { bridge: "root", bridgev: "root", sold: "mallory" },
            pages: [[pkg("root", "tokens")], [pkg("root", "bridge", "bridgev", "sold")], [pkg("root", "never-read")]],
        });
        expect(await readVerifiers("bridge", ask)).toEqual(["bridge", "bridgev"]);
        expect(asked.map(([service]) => service)).toEqual(["accounts", "auth-delg", "packages", "packages", "accounts", "auth-delg", "accounts"]);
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
        expect(asked.map(([service]) => service)).toEqual(["accounts", "auth-delg", "packages", "packages", "packages", "accounts", "auth-delg", "accounts"]);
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
    it("an app with no owner may name itself, and nothing is asked of the packages: only whether its own validator is an account", async () => {
        const { ask, asked } = node({ owner: {}, pages: [[pkg("root", "bridge", "bridgev")]] });
        expect(await readVerifiers("bridge", ask)).toEqual(["bridge"]);
        expect(asked.map(([service]) => service)).toEqual(["accounts", "auth-delg", "accounts"]);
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
        // (The second: whether its own validator is an account. The old row at auth-delg is not read.)
        expect(asked.map(([service]) => service)).toEqual(["accounts", "accounts"]);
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
        // (The last request is about the app's own validator: the two before it are about the package's accounts.)
        expect(asked.at(-3)![1]).toBe('query { a0: getAccount(accountName: "bridgev") { authService } }');
        expect(asked.at(-2)![1]).toBe('query { a0: owner(account: "bridgev") { owner } }');
    });
    // AN ACCOUNT'S NAME IS WHAT THE TREE'S SHARED RULE SAYS (gofractally/psibase#2845): 1 to 24 characters. The name put
    // into a query was held to twenty.
    for (const app of ["app-of-21-characters0", "a-name-of-24-characters0"])
        it(`AN APP WHOSE NAME IS ${app.length} CHARACTERS GOT NO VERIFIER LIST (every evidence its plugin attached was refused): it gets its list, and a verify service with a name that long is asked about and allowed`, async () => {
            // (A verify service of the longest name, and one whose name begins with a digit: accounts, not apps.)
            const longest = "verify-of-24-characters0";
            const { ask, asked } = node({ owner: { [app]: "root", [longest]: "root", "4verify": "root" }, pages: [[pkg("root", app, longest, "4verify")]] });
            expect(await readVerifiers(app, ask)).toEqual(["4verify", app, longest]);
            expect(asked[0][1]).toBe(`query { getAccount(accountName: "${app}") { authService } }`);
            expect(asked.at(-2)![1]).toBe(`query { a0: owner(account: "4verify") { owner } a1: owner(account: "${longest}") { owner } }`);
        });
    it("what is no account's name was put into a query: a hyphen at its end, two together, a sub-account's number that is none (0, a leading zero, more than 255); nor is one of more than 24 characters or the text of a number; NOR A SUB-ACCOUNT'S NAME, which was asked about and allowed on a package's word (gofractally/psibase#2954)", async () => {
        // (The two sub-accounts are accounts, under auth-delg, and auth-delg names the app's owner for each: all a package's service needs.)
        const world = { owner: { bridge: "root", bridgev: "root", "bridgev+7": "root", "bridgev+255": "root" }, auth: { "bridgev+7": "auth-delg", "bridgev+255": "auth-delg" } };
        const not = ["bridgev-", "bridge--v", "bridgev+0", "bridgev+07", "bridgev+256", "bridgev+", "+7", "bridgev+7+7", "a-name-of-25-characters00", "#nxrm5mstz3saa"];
        const { ask, asked } = node({ ...world, pages: [[pkg("root", "bridge", "bridgev", "bridgev+7", "bridgev+255", ...not)]] });
        expect(await readVerifiers("bridge", ask)).toEqual(["bridge", "bridgev"]);
        expect(asked.at(-3)![1]).toBe('query { a0: getAccount(accountName: "bridgev") { authService } }');
        expect(asked.at(-2)![1]).toBe('query { a0: owner(account: "bridgev") { owner } }');
        // (And an app so named gets no list, with nothing asked.)
        const none: [string, string][] = [];
        for (const app of [...not, ""]) await readVerifiers(app, async (_s, q) => (none.push([app, q]), undefined));
        expect(none).toEqual([]);
    });

    // ---- AN APP'S OWN VALIDATOR: `<app>+255` (gofractally/psibase#2954) ----
    // The terminal's scenes (rust/psicl/src/driver.rs, "an app's own validator"), one for one and on the same
    // tables; then what the terminal has no scene for: the requests, their order and their count.

    /** A code hash as `setcode` says one; the hash of a row without code; and what is as long as a hash and none. */
    const SOME_CODE = "8F434346648F6B96DF89DDA901C5176B10A6D83961DD3C1AC88B59B2DC327AA4";
    const NO_CODE = "0".repeat(64);
    const NO_HASH = "8F434346648F6B96DF89DDA901C5176B10A6D83961DD3C1AC88B59B2DC327AAG";
    /** A validator's code row as a chain has it: code, and NO FLAG (the flag `isVerify` is the chain's own verify services', and no app's install sets it). */
    const WITH_CODE = { codeHash: SOME_CODE, flags: [] as string[] };
    /**
     * Apps, by the name their address has, which is what a plugin's piece names: one whose number gives its name
     * back, and two whose name is HASHED (the chain's own text of each begins `#`): a short one, and one of 24
     * characters, as every name that long is.
     */
    const APPS = ["ethrelay", "tkbznonku", "abcdefghijklmnopqrstuvwx"];
    /** Accounts BY NUMBER, in the order of their numbers: the tree's one rule (an account is not its text, and the order of a list is nobody's). */
    const numbers = (list: string[] | undefined) => list?.map((account) => accountNumberFromString(account)).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
    /**
     * An app that was deployed from a folder, and what the chain says of its validator: no owner at auth-delg and
     * no package (a folder's deploy records none); the validator's account, or none; its code row, or none.
     */
    const folder = (app: string, exists: boolean, code?: { codeHash?: unknown; flags?: unknown }) =>
        node({ owner: {}, auth: { [app]: "auth-sig", ...(exists ? { [`${app}+255`]: "auth-sig" } : {}) }, ...(code ? { code: { [`${app}+255`]: code } } : {}), pages: [] });

    /** Cases compared in ONE assertion: a fault shows every case it turns, by its name, and not only the first of them. */
    const cases = () => {
        const got: [string, unknown][] = [];
        const want: [string, unknown][] = [];
        return { got, want, add: (name: string, is: unknown, shouldBe: unknown) => void (got.push([name, is]), want.push([name, shouldBe])) };
    };
    /** A list as it is compared: its accounts by number; or that there is none. */
    const byNumber = (list: string[] | undefined) => numbers(list) ?? "NO LIST";
    /** The entries of `list` that are `account` (by number), AS TEXT: how the list spells that account. */
    const spelled = (list: string[] | undefined, account: string) => list?.filter((entry) => accountNumberFromString(entry) === accountNumberFromString(account));

    it("AN APP'S VALIDATOR IS ITS PLUGIN'S TO NAME: `<app>+255`, where the chain says now that it is an account and that it has code; NO FLAG IS ASKED OF IT (a validator's code row carries none); no owner and no package is needed", async () => {
        const c = cases();
        for (const app of APPS) {
            const validator = `${app}+255`;
            const list = await readVerifiers(app, folder(app, true, WITH_CODE).ask);
            c.add(`${app}: its list`, byNumber(list), numbers([app, validator]));
            // THE TEXT of the entry is the app's own name and `+255`, for a hashed app too: what a plugin's piece
            // names, to the letter (the check before signing compares the two texts: consent.ts, EVIDENCE).
            c.add(`${app}: how its list spells the validator`, spelled(list, validator), [validator]);
            // (A hash in small letters.)
            const small = folder(app, true, { codeHash: SOME_CODE.toLowerCase() });
            c.add(`${app}: a hash in small letters`, byNumber(await readVerifiers(app, small.ask)), numbers([app, validator]));
        }
        // Beside what the app's package installed with it under its owner; a key verifier of that package stays out.
        const beside = node({
            owner: { ethrelay: "bridgeco", "verify-rly": "bridgeco", "verify-k1": "bridgeco" },
            auth: { "ethrelay+255": "auth-sig" },
            code: { "ethrelay+255": WITH_CODE },
            pages: [[pkg("bridgeco", "ethrelay", "verify-rly", "verify-k1")]],
        });
        c.add("ethrelay: beside its package's verify service and a key verifier", byNumber(await readVerifiers("ethrelay", beside.ask)), numbers(["ethrelay", "ethrelay+255", "verify-rly"]));
        expect(c.got).toEqual(c.want);
    });
    it("THE RULE ITSELF (`allowedVerifiers`): the two things the chain says, both of them; the app's own sub-account 255 and no other account; a key verifier stays out beside it", () => {
        const all = { exists: true, hasCode: true };
        const c = cases();
        for (const app of APPS) {
            c.add(`${app}: both`, numbers(allowedVerifiers(app, undefined, [], owners({}), all)), numbers([app, `${app}+255`]));
            for (const lacking of [{ ...all, exists: false }, { ...all, hasCode: false }, { exists: false, hasCode: false }])
                c.add(`${app}: ${JSON.stringify(lacking)}`, numbers(allowedVerifiers(app, undefined, [], owners({}), lacking)), numbers([app]));
            // (Nothing said of a validator is none.)
            c.add(`${app}: nothing said`, numbers(allowedVerifiers(app, undefined, [], owners({}))), numbers([app]));
        }
        // A sub-account is no app: its 255 is its primary's, not its own.
        c.add("ethrelay+7, a sub-account: both", numbers(allowedVerifiers("ethrelay+7", undefined, [], owners({}), all)), numbers(["ethrelay+7"]));
        // A key verifier the app's package installed stays out beside it.
        const installed = [pkg("bridgeco", "ethrelay", "verify-k1", "verify-rly")];
        c.add(
            "ethrelay: both, beside its package's verify service and a key verifier",
            numbers(allowedVerifiers("ethrelay", "bridgeco", installed, owners({ "verify-k1": "bridgeco", "verify-rly": "bridgeco" }), all)),
            numbers(["ethrelay", "ethrelay+255", "verify-rly"]),
        );
        expect(c.got).toEqual(c.want);
    });
    it("NOT WHERE THE CHAIN DOES NOT SAY BOTH: no such account (though a code row of its number is there), no code row, a row without code; and A VALIDATOR WHOSE CODE CARRIES NO FLAG, OR ANY, IS LISTED: the flag is not asked", async () => {
        const c = cases();
        for (const app of APPS) {
            const alone = numbers([app]);
            const listed = async (exists: boolean, code?: { codeHash?: unknown; flags?: unknown }) => byNumber(await readVerifiers(app, folder(app, exists, code).ask));
            // No such account, though `setcode` has a code row of its number (it keeps a row for any number its `setFlags` was given).
            c.add(`${app}: no such account, a code row of its number`, await listed(false, WITH_CODE), alone);
            // AN ACCOUNT IS WHERE `getAccount` IS AN OBJECT, as the terminal reads it: an answer that is anything else is no account.
            for (const answer of [true, 1, "auth-sig", ["auth-sig"]]) {
                const good = folder(app, true, WITH_CODE).ask;
                const ask = async (service: string, query: string) => (service === "accounts" && query.includes(`"${app}+255"`) ? JSON.stringify({ data: { getAccount: answer } }) : good(service, query));
                c.add(`${app}: getAccount is ${JSON.stringify(answer)}`, byNumber(await readVerifiers(app, ask)), alone);
            }
            // The account, and no code row.
            c.add(`${app}: the account, no code row`, await listed(true), alone);
            // A row without code (the zero hash), though it carries the flag; and one whose hash is no hash: short, no hex, empty, too long, no text.
            for (const codeHash of [NO_CODE, "8F43", NO_HASH, "", `${SOME_CODE}00`, 7, null, undefined, [SOME_CODE]])
                c.add(`${app}: codeHash ${JSON.stringify(codeHash) ?? "not said"}`, await listed(true, { codeHash, flags: ["isVerify"] }), alone);
            // CODE, WHATEVER ITS ROW'S FLAGS: none (what a validator has on a chain), the chain's own verify flag, any other, none said.
            for (const flags of [[], ["isVerify"], ["isPrivileged", "allowSubjectiveMode", "allowCallbackMode"], undefined])
                c.add(`${app}: code, flags ${JSON.stringify(flags) ?? "not said"}`, await listed(true, { codeHash: SOME_CODE, flags }), numbers([app, `${app}+255`]));
        }
        expect(c.got).toEqual(c.want);
    });
    it("NO OTHER SUB-ACCOUNT OF AN APP IS ITS VALIDATOR: `+1` and `+254` are accounts and have code, and are on no list", async () => {
        const auth = { ethrelay: "auth-sig", "ethrelay+1": "auth-sig", "ethrelay+254": "auth-sig" };
        const code = { "ethrelay+1": WITH_CODE, "ethrelay+254": WITH_CODE };
        expect(numbers(await readVerifiers("ethrelay", node({ owner: {}, auth, code, pages: [] }).ask))).toEqual(numbers(["ethrelay"]));
        const with255 = node({ owner: {}, auth: { ...auth, "ethrelay+255": "auth-sig" }, code: { ...code, "ethrelay+255": WITH_CODE }, pages: [] });
        expect(numbers(await readVerifiers("ethrelay", with255.ask))).toEqual(numbers(["ethrelay", "ethrelay+255"]));
    });
    it("ANOTHER APP'S VALIDATOR IS ON NO OTHER APP'S LIST (the bridge's plugin naming `ethrelay+255`): not though one owner has both apps and one package installed both; and NO SUB-ACCOUNT COMES FROM A PACKAGE'S WORD, though the package lists it and auth-delg gives it the apps' owner", async () => {
        const owner = { ethbridge: "bridgeco", ethrelay: "bridgeco", "verify-eth": "bridgeco" };
        const both = node({
            owner,
            auth: { "ethrelay+255": "auth-sig", "ethbridge+255": "auth-sig" },
            code: { "ethrelay+255": WITH_CODE, "ethbridge+255": WITH_CODE },
            pages: [[pkg("bridgeco", "ethbridge", "ethrelay", "verify-eth")]],
        });
        // (The bridge has its own, and the relay's has code as the bridge's has: the bridge's list has the one and not the other.)
        expect(numbers(await readVerifiers("ethbridge", both.ask))).toEqual(numbers(["ethbridge", "ethbridge+255", "ethrelay", "verify-eth"]));
        // ON A PACKAGE'S WORD ONLY: the package lists the sub-accounts themselves, and each is an account under
        // auth-delg whose row names the apps' owner (all that a package's service needs).
        const subs = ["ethrelay+255", "ethbridge+255", "ethbridge+7"];
        const worded = node({
            owner: { ...owner, ...Object.fromEntries(subs.map((sub) => [sub, "bridgeco"])) },
            auth: Object.fromEntries(subs.map((sub) => [sub, "auth-delg"])),
            code: { "ethrelay+255": WITH_CODE, "ethbridge+255": { codeHash: NO_CODE }, "ethbridge+7": WITH_CODE },
            pages: [[pkg("bridgeco", "ethbridge", "ethrelay", "verify-eth", ...subs)]],
        });
        // (The bridge's own validator holds no code: it is not named either, for all the package and auth-delg say.)
        expect(numbers(await readVerifiers("ethbridge", worded.ask))).toEqual(numbers(["ethbridge", "ethrelay", "verify-eth"]));
        // And none of the three is asked about as a package's service: the two requests name the two primary accounts.
        expect(worded.asked.slice(3, 5)).toEqual([
            ["accounts", 'query { a0: getAccount(accountName: "ethrelay") { authService } a1: getAccount(accountName: "verify-eth") { authService } }'],
            ["auth-delg", 'query { a0: owner(account: "ethrelay") { owner } a1: owner(account: "verify-eth") { owner } }'],
        ]);
        expect(numbers(packageServices("ethbridge", "bridgeco", [pkg("bridgeco", "ethbridge", "ethrelay", "verify-eth", ...subs)]))).toEqual(numbers(["ethrelay", "verify-eth"]));
        // Nor does a sub-account count among the services a client reads the owners of: the most a client reads, and three sub-accounts beside them, is a list.
        const most = Array.from({ length: MAX_PACKAGE_SERVICES }, (_, i) => `s${String(i).padStart(3, "0")}`);
        const beside = ["bridge+1", "s000+255", "s001+7"];
        const full = node({
            owner: Object.fromEntries(["bridge", ...most, ...beside].map((name) => [name, "root"])),
            auth: Object.fromEntries(beside.map((sub) => [sub, "auth-delg"])),
            pages: [[pkg("root", "bridge", ...most, ...beside)]],
        });
        expect(numbers(await readVerifiers("bridge", full.ask))).toEqual(numbers(["bridge", ...most]));
    });
    it("A READ OF THE VALIDATOR THAT FAILS IS NO LIST AT ALL (never the list without it): `accounts` or `setcode` not answering, refusing, answering what is no JSON, or not reached", async () => {
        const failures: [string, (good: string) => string | undefined][] = [
            ["no answer", () => undefined],
            ["a refusal", () => JSON.stringify({ errors: [{ message: "no" }] })],
            ["a refusal beside the answer", (good) => JSON.stringify({ ...JSON.parse(good), errors: [{ message: "no" }] })],
            ["no JSON", () => "<html>"],
            [
                "not reached",
                () => {
                    throw new Error("offline");
                },
            ],
        ];
        const c = cases();
        for (const app of APPS)
            for (const service of ["accounts", "setcode"])
                for (const [what, fail] of failures) {
                    // (Everything else is answered, and the validator has code: but for the one failed read the list has it.)
                    const good = folder(app, true, WITH_CODE).ask;
                    const ask = async (to: string, query: string) => {
                        const answer = (await good(to, query))!;
                        return to === service && query.includes(`"${app}+255"`) ? fail(answer) : answer;
                    };
                    c.add(`${app}: ${service}, ${what}`, byNumber(await readVerifiers(app, ask)), "NO LIST");
                }
        expect(c.got).toEqual(c.want);
    });
    it("THE REQUESTS ABOUT THE VALIDATOR, THEIR ORDER AND THEIR COUNT: `accounts` for the account's row, then `setcode` for its code row ONLY where `accounts` said there is such an account; both after every other request; none for an app that is itself a sub-account", async () => {
        // An app with an owner and a package: the requests that were there, then the two.
        const world = { owner: { ethrelay: "bridgeco", "verify-rly": "bridgeco" }, pages: [[pkg("bridgeco", "ethrelay", "verify-rly")]] };
        const there = node({ ...world, auth: { "ethrelay+255": "auth-sig" }, code: { "ethrelay+255": WITH_CODE } });
        await readVerifiers("ethrelay", there.ask);
        expect(there.asked.map(([service]) => service)).toEqual(["accounts", "auth-delg", "packages", "accounts", "auth-delg", "accounts", "setcode"]);
        expect(there.asked.slice(-2)).toEqual([
            ["accounts", 'query { getAccount(accountName: "ethrelay+255") { authService } }'],
            // (The hash and NOTHING ELSE: no flag is asked of a validator's code.)
            ["setcode", 'query { code(account: "ethrelay+255") { codeHash } }'],
        ]);
        // No such account, though `setcode` has a row with code for its number: the code row is NOT asked for.
        const absent = node({ ...world, code: { "ethrelay+255": WITH_CODE } });
        await readVerifiers("ethrelay", absent.ask);
        expect(absent.asked.map(([service]) => service)).toEqual(["accounts", "auth-delg", "packages", "accounts", "auth-delg", "accounts"]);
        // A folder's app (no owner, no package), by a readable and by a hashed name: its own row, then the two.
        // Each names the validator by the app's own name and `+255`, never by the text of a number.
        const c = cases();
        for (const app of APPS) {
            const { ask, asked } = folder(app, true, WITH_CODE);
            await readVerifiers(app, ask);
            c.add(app, asked, [
                ["accounts", `query { getAccount(accountName: "${app}") { authService } }`],
                ["accounts", `query { getAccount(accountName: "${app}+255") { authService } }`],
                ["setcode", `query { code(account: "${app}+255") { codeHash } }`],
            ]);
        }
        expect(c.got).toEqual(c.want);
        // AN APP THAT IS ITSELF A SUB-ACCOUNT HAS NO VALIDATOR: nothing is asked about one, and "its" 255 (its
        // primary's, an account with code) is not on its list.
        const sub = node({ owner: {}, auth: { "ethrelay+7": "auth-sig", "ethrelay+255": "auth-sig" }, code: { "ethrelay+255": WITH_CODE }, pages: [] });
        expect(numbers(await readVerifiers("ethrelay+7", sub.ask))).toEqual(numbers(["ethrelay+7"]));
        expect(sub.asked).toEqual([["accounts", 'query { getAccount(accountName: "ethrelay+7") { authService } }']]);
    });

    describe("WHERE THE LIST MEETS WHAT A PLUGIN NAMES (the check before signing, consent.ts EVIDENCE): the list's entry is the text `<app>+255`, the piece names the same account by its number, and numbers are compared", () => {
        /** A person signed in by a name their number gives back, and by one that is hashed. */
        const USERS = ["alice", "carol-whose-name-is-long"];
        const CLAIM = Uint8Array.of(7, 7);
        const PROOF = Uint8Array.of(9, 9, 9);
        /** The check, for `user` at `page`'s own page, of one action of `page` with these pieces, against the lists `verifiers` answers. */
        const checkedAs = async (user: string, page: string, evidence: Evidence[], verifiers: NonNullable<ConsentStores["verifiers"]>, codeHash: (account: string) => Uint8Array = codeOf) => {
            const result = await checkHostTransaction(packTransaction(named([{ sender: user, ...act(page, "relay") }])), claims({ user, page, opener: page, evidence }), {
                ...stores("none", [], undefined, codeHash),
                enteredAs: async () => user,
                verifiers,
            });
            return result.ok ? result.checked : result.why;
        };
        /** The lists as verifiers.ts reads them from a chain. */
        const fromChain = (ask: (service: string, query: string) => Promise<string | undefined>) => (app: string) => readVerifiers(app, ask);
        /** What was checked: the page's own transaction, with this one piece, and its claim with the hash of the code the validator holds (never the validator's number). */
        const signedFor = (validator: string) => expect.objectContaining({ branch: "own", evidence: [{ verifyService: numberOf(validator), claim: { verifier: codeOf(validator), data: CLAIM }, proof: PROOF }] });

        it("an app's own validator WHOSE CODE CARRIES NO FLAG, named by its own plugin, is signed for; the claim carries the hash of the code the validator holds", async () => {
            const c = cases();
            for (const user of USERS)
                for (const app of APPS) {
                    const validator = `${app}+255`;
                    c.add(`${user}, ${app}`, await checkedAs(user, app, [piece(validator, CLAIM, PROOF, app)], fromChain(folder(app, true, WITH_CODE).ask)), signedFor(validator));
                }
            expect(c.got).toEqual(c.want);
        });
        it("A VALIDATOR WHOSE CODE IS A KEY CHECKER'S IS REFUSED, by the hash of that code: the code a standard checker account holds now, and the hash the sender's record holds beside a key", async () => {
            const c = cases();
            for (const user of USERS)
                for (const app of APPS)
                    for (const hash of [HASH_LISTED, HASH_RECORDED]) {
                        const validator = `${app}+255`;
                        const copy = (account: string) => (account === validator ? hash : codeOf(account));
                        c.add(
                            `${user}, ${app}, ${hashText(hash)}`,
                            await checkedAs(user, app, [piece(validator, CLAIM, PROOF, app)], fromChain(folder(app, true, WITH_CODE).ask), copy),
                            `evidence: ${validator} holds code that checks a key: a key's checker checks signatures, not evidence`,
                        );
                    }
            expect(c.got).toEqual(c.want);
        });
        it("ATTACHED BY ANOTHER APP'S PLUGIN: on the bridge's page, the relay's plugin attaches a piece for the relay's own validator, and it is signed for", async () => {
            const chain = node({
                owner: { ethbridge: "bridgeco", ethrelay: "bridgeco" },
                auth: { "ethrelay+255": "auth-sig" },
                code: { "ethrelay+255": WITH_CODE },
                pages: [[pkg("bridgeco", "ethbridge", "ethrelay")]],
            });
            const c = cases();
            for (const user of USERS) c.add(user, await checkedAs(user, "ethbridge", [piece("ethrelay+255", CLAIM, PROOF, "ethrelay")], fromChain(chain.ask)), signedFor("ethrelay+255"));
            expect(c.got).toEqual(c.want);
        });
        it("ANOTHER APP'S VALIDATOR IS REFUSED WHATEVER A LIST SAYS, as the broker refuses it: the page's own plugin naming the relay's, and the relay's plugin naming the page's", async () => {
            const lists: Record<string, string[]> = { ethbridge: ["ethbridge", "ethrelay+255", "ethbridge+255"], ethrelay: ["ethrelay", "ethrelay+255", "ethbridge+255"] };
            const listed = async (app: string) => lists[app];
            const c = cases();
            for (const user of USERS) {
                c.add(`${user}: the page's own plugin names the relay's`, await checkedAs(user, "ethbridge", [piece("ethrelay+255", CLAIM, PROOF, "ethbridge")], listed), "evidence: ethrelay+255 is not a verify service of ethbridge's");
                // (On the bridge's page: whose validator a piece may name follows who ATTACHED it, not whose page it is.)
                c.add(`${user}: the relay's plugin names the page's`, await checkedAs(user, "ethbridge", [piece("ethbridge+255", CLAIM, PROOF, "ethrelay")], listed), "evidence: ethbridge+255 is not a verify service of ethrelay's");
            }
            expect(c.got).toEqual(c.want);
        });
        it("NO OTHER SUB-ACCOUNT is what a piece may name, though a list has that very account: of an app whose number spells its name, and of one numbered by a hash, whose own primary does not open its other sub-accounts", async () => {
            // (Each case is on the app's own page: the account is said by the page's own name and the sub-account's
            // number, also where the app's number spells no name. THE FAULT: it is said by the text of its number.)
            const notNamed = (name: string) => `evidence: ${JSON.stringify(name)} is not what a piece of evidence may name: an app's name, or an app's name and +255 (its validator)`;
            const c = cases();
            for (const user of USERS)
                for (const app of APPS)
                    for (const sub of [1, 7, 254]) {
                        const name = `${app}+${sub}`;
                        c.add(`${user}, ${name}`, await checkedAs(user, app, [piece(name, CLAIM, PROOF, app)], async () => [app, name]), notNamed(name));
                    }
            expect(c.got).toEqual(c.want);
        });
        it("AN APP NUMBERED BY A HASH NAMES ITS OWN ACCOUNT TOO, and nobody else names it: on its own page its own piece is signed for; the same account in the piece of an app whose package installed it is refused, listed or not", async () => {
            const c = cases();
            for (const user of USERS)
                for (const app of APPS) {
                    c.add(`${user}, ${app}: its own`, await checkedAs(user, app, [piece(app, CLAIM, PROOF, app)], async () => [app]), signedFor(app));
                    // (On the bridge's page, the bridge's own plugin, and the bridge's list holds the account.)
                    const refused = `evidence: ${JSON.stringify(accountName(numberOf(app)))} is not what a piece of evidence may name: an app's name, or an app's name and +255 (its validator)`;
                    c.add(`${user}, ${app}: named by ethbridge`, await checkedAs(user, "ethbridge", [piece(app, CLAIM, PROOF, "ethbridge")], async () => ["ethbridge", app]), app === "ethrelay" ? signedFor(app) : refused);
                }
            expect(c.got).toEqual(c.want);
        });
        it("A PIECE AND A LIST'S ENTRY ARE COMPARED AS NUMBERS: a list that writes an app's validator by the text of its number holds the account the app's piece names", async () => {
            const c = cases();
            for (const user of USERS)
                for (const app of APPS) {
                    const validator = `${app}+255`;
                    c.add(`${user}, ${app}`, await checkedAs(user, app, [piece(validator, CLAIM, PROOF, app)], async () => [accountName(numberOf(validator))]), signedFor(validator));
                }
            expect(c.got).toEqual(c.want);
        });
    });
});
