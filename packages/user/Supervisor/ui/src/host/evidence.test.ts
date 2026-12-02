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
    checkHostTransaction,
    checkSubmit,
    evidenceOutOfBounds,
    sameSigned,
} from "./consent";
import { NO_ARGUMENTS, type PackedClaim, type Transfer, accountNumber, claimsOf, packSignedTransaction, packTransaction, packTransfer, signedOf } from "./transaction";
import { MAX_PACKAGE_ACCOUNTS, allowedVerifiers, packageAccounts, readVerifiers } from "./verifiers";

const n = (name: string) => accountNumber(name)!;
type Act = { service: string; method: string; data: Uint8Array };
const act = (service: string, method = "act", data: Uint8Array = Uint8Array.of(1, 2, 3)): Act => ({ service, method, data });
const piece = (verifyService = "bridgev", claim: Uint8Array = Uint8Array.of(7, 7), proof: Uint8Array = Uint8Array.of(9, 9, 9)): Evidence => ({ verifyService, claim, proof });

/** A browser where alice is entered at every app; the host's list for the bridge is itself and `bridgev`. */
const stores = (list: Record<string, string[] | undefined> | "none" | "throws" = { bridge: ["bridge", "bridgev"] }, asked: string[] = []): ConsentStores => ({
    enteredAs: async () => "alice",
    vouched: async () => true,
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
const claims = (change: Partial<Claims> = {}): Claims => ({ chain: "c0ffee", user: "alice", page: "bridge", opener: "bridge", under: undefined, fuel: 0, confirm: false, ...change });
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
    it("no evidence: nothing is asked of the chain, and the checked evidence is empty", async () => {
        const asked: string[] = [];
        const checked = (await check([act("bridge")], {}, stores({ bridge: ["bridge"] }, asked))) as Checked;
        expect(checked.evidence).toEqual([]);
        expect((await check([act("bridge")], { evidence: [] }, stores({}, asked))) as Checked).toMatchObject({ evidence: [] });
        expect(asked).toEqual([]);
    });
    it("the list is asked for the PAGE's app, whatever the plugin that submitted is called", async () => {
        const asked: string[] = [];
        await check([act("bridge")], { evidence: [piece()], opener: "other" }, stores(undefined, asked));
        expect(asked).toEqual(["bridge"]);
    });
    it("DEFAULT DENY: no list here, a list that could not be read, a reader that throws", async () => {
        const evidence = [piece("bridge")];
        expect(await why([act("bridge")], { evidence }, stores("none"))).toMatch(/could not be asked which verify services/);
        expect(await why([act("bridge")], { evidence }, stores({ bridge: undefined }))).toMatch(/could not be asked which verify services/);
        expect(await why([act("bridge")], { evidence }, stores("throws"))).toMatch(/^unexpected: /);
    });
    it("refused: a verify service that is not on the host's list (another app's, the page's own when the list lacks it, one that is no account)", async () => {
        expect(await why([act("bridge")], { evidence: [piece("tokens2")] })).toBe("evidence: tokens2 is not a verify service of bridge's");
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
        expect(await why([act("tokens2")], { page: "shop", under: "tokens2" }, stores({}))).toBe("SIGNED");
        expect(await why([act("tokens2")], { page: "shop", under: "tokens2", evidence: [piece("tokens2")] }, stores({ shop: ["shop", "tokens2"], tokens2: ["tokens2"] }))).toBe(
            "evidence: a transaction with evidence is not signed under a standing permission",
        );
    });
    it("refused, not asked about: a transaction with evidence that would need the user's word", async () => {
        expect(await why([act("bridge")], { confirm: true, evidence: [piece()] })).toMatch(/^evidence: .* it is not asked about$/);
    });
    it("refused: an action of another service beside the evidence (it is the app's own transaction's alone)", async () => {
        expect(await why([act("bridge"), act("tokens2")], { evidence: [piece()] })).toMatch(/an action of another service is not signed for a page of bridge/);
    });
    it("a fuel prefix of the pinned shape may lead it, as it may any own transaction", async () => {
        const refill: Transfer = {
            token: 1,
            from: { trustee: n("alice"), beneficiary: n("alice"), kind: 0, tag: "" },
            to: { trustee: n("vserver"), beneficiary: n("alice"), kind: 2, tag: "" },
            amount: 801n,
            memo: "Refilling resource buffer",
            data: new Uint8Array(0),
            requireAck: false,
        };
        const actions = [act("tokens2", "transfer", packTransfer(refill)), act("vserver", "refresh_res", NO_ARGUMENTS), act("bridge", "deposit")];
        expect(await why(actions, { fuel: 2, evidence: [piece()] })).toBe("SIGNED");
    });
    it("`checkSubmit` hands the broker's evidence to the check", async () => {
        const request = { actions: [act("bridge")], confirm: false, under: undefined, fuel: 0, opener: "bridge" };
        expect((await checkSubmit({ ...request, evidence: [piece()] }, "bridge", "alice", "c0ffee", stores())).evidence).toHaveLength(1);
        await expect(checkSubmit({ ...request, evidence: [piece("tokens2")] }, "bridge", "alice", "c0ffee", stores())).rejects.toThrow(/tokens2 is not a verify service of bridge's/);
    });
});

describe("EVIDENCE BOUNDS: the contract's, checked again before signing", () => {
    const bytes = (length: number) => new Uint8Array(length);
    it("are the runtime's numbers (psibase_client_plugin::host)", () => {
        expect([MAX_EVIDENCE, MAX_PROOF, MAX_PROOFS_TOTAL, MAX_CLAIM]).toEqual([8, 1 << 20, 1 << 20, 64]);
        expect([...KEY_VERIFIERS]).toEqual(["verify-sig", "verify-k1", "verify-r1", "verify-br1"]);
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
        expect(evidenceOutOfBounds([{ verifyService: "bridgev", claim: "07" as unknown as Uint8Array, proof: bytes(1) }])).toBe("a claim and a proof are bytes");
    });
    it("out of bounds is refused by the check, before the chain is asked for the list", async () => {
        const asked: string[] = [];
        expect(await why([act("bridge")], { evidence: Array.from({ length: 9 }, () => piece()) }, stores(undefined, asked))).toBe("evidence: a transaction carries at most 8 pieces of evidence");
        expect(await why([act("bridge")], { evidence: [piece("bridgev", bytes(0))] }, stores(undefined, asked))).toBe("evidence: a claim is 1 to 64 bytes");
        expect(await why([act("bridge")], { evidence: "all of it" as unknown as Evidence[] }, stores(undefined, asked))).toBe("the evidence is not a list");
        expect(asked).toEqual([]);
    });
});

describe("what leaves is what was checked: the claims and the proofs too (`sameSigned`)", () => {
    const tapos = { expiration: 1_800_000_000n, refBlockSuffix: 7, flags: 0, refBlockIndex: 3 };
    const KEY: PackedClaim = { service: n("verify-sig"), data: Uint8Array.of(0xaa, 0xbb) };
    const SIGNATURE = Uint8Array.of(0x51, 0x67);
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
        expect(sameSigned(signed(actions, [KEY, ...asClaims(evidence)], [SIGNATURE, evidence[0].proof, evidence[1].proof]), checked)).toBe(true);
    });
    it("without evidence: the key store's own claim and proof (one, of a key verifier; or none, for an account that signs with no key) and nothing else", async () => {
        const checked = await checkedWith([]);
        expect(sameSigned(signed(actions, [KEY], [SIGNATURE]), checked)).toBe(true);
        // A claim or a proof nobody checked:
        expect(sameSigned(signed(actions, [KEY, asClaims(evidence)[0]], [SIGNATURE, evidence[0].proof]), checked)).toBe(false);
        expect(sameSigned(signed(actions, [KEY], [SIGNATURE, Uint8Array.of(1)]), checked)).toBe(false);
        expect(sameSigned(signed(actions, [KEY, KEY], [SIGNATURE, SIGNATURE]), checked)).toBe(false);
        // None at all (an account whose auth service asks for no key): as it is signed today.
        expect(sameSigned(signed(actions, [], []), checked)).toBe(true);
        // A proof with no claim, and a first claim that is not a key's:
        expect(sameSigned(signed(actions, [], [SIGNATURE]), checked)).toBe(false);
        expect(sameSigned(signed(actions, [{ service: n("bridgev"), data: Uint8Array.of(1) }], [SIGNATURE]), checked)).toBe(false);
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
            ["another verify service", [KEY, { ...a, service: n("tokens2") }, b], [SIGNATURE, pa, pb]],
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
        ];
        for (const [what, claimList, proofs] of cases) expect(sameSigned(signed(actions, claimList, proofs), checked), what).toBe(false);
        // An account that signs with no key: the evidence alone, exactly.
        expect(sameSigned(signed(actions, [a, b], [pa, pb]), checked), "no key claim").toBe(true);
        expect(sameSigned(signed(actions, [b, a], [pb, pa]), checked), "no key claim, reordered").toBe(false);
        expect(sameSigned(signed(actions, [a], [pa]), checked), "no key claim, one missing").toBe(false);
    });
    it("NOT the one: other actions, though the claims and proofs are the checked ones; and bytes that are no signed transaction", async () => {
        const checked = await checkedWith(evidence);
        const rest: [PackedClaim[], Uint8Array[]] = [[KEY, ...asClaims(evidence)], [SIGNATURE, evidence[0].proof, evidence[1].proof]];
        expect(sameSigned(signed([act("bridge", "deposit"), act("bridge", "more")], ...rest), checked)).toBe(false);
        expect(sameSigned(signed([act("bridge", "deposit", Uint8Array.of(1, 2, 4))], ...rest), checked)).toBe(false);
        expect(sameSigned(Uint8Array.of(1, 2, 3), checked)).toBe(false);
        expect(sameSigned(new Uint8Array(0), checked)).toBe(false);
    });
    it("every key verifier's claim may be the first", async () => {
        const checked = await checkedWith([]);
        for (const key of KEY_VERIFIERS) expect(sameSigned(signed(actions, [{ service: n(key), data: Uint8Array.of(1) }], [SIGNATURE]), checked), key).toBe(true);
    });
});

describe("the host's list of an app's verify services (verifiers.ts; one rule with rust/clpsi/src/driver.rs)", () => {
    const pkg = (owner: string, ...accounts: string[]) => ({ owner, accounts });
    const owners = (o: Record<string, string>) => new Map(Object.entries(o));

    it("the app itself, always; with no owner, nothing else", () => {
        expect(allowedVerifiers("bridge", undefined, [pkg("root", "bridge", "bridgev")], owners({ bridgev: "root" }))).toEqual(["bridge"]);
        expect(allowedVerifiers("bridge", "root", [], owners({}))).toEqual(["bridge"]);
    });
    it("an account of a package that lists the app under the app's owner, whose owner NOW is that owner", () => {
        const packages = [pkg("root", "bridge", "bridgev", "r-bridge"), pkg("root", "tokens2", "nft")];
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
    it("at most 32 accounts of a package are read, in the order of their names; the rest are not allowed", () => {
        const names = Array.from({ length: 40 }, (_, i) => `v${String(i).padStart(2, "0")}`);
        const { accounts, more } = packageAccounts("bridge", "root", [pkg("root", "bridge", ...[...names].reverse())]);
        expect(accounts).toEqual(names.slice(0, MAX_PACKAGE_ACCOUNTS));
        expect(more).toBe(true);
        const allowed = allowedVerifiers("bridge", "root", [pkg("root", "bridge", ...names)], owners(Object.fromEntries(names.map((v) => [v, "root"]))));
        expect(allowed).toHaveLength(MAX_PACKAGE_ACCOUNTS + 1);
        expect(allowed).not.toContain("v32");
    });

    it("THE TERMINAL'S CASES, one for one (rust/clpsi/src/driver.rs, `an_apps_verify_services_are_its_own_account_and_its_owners_package_with_it_owned_by_that_owner_now` and `the_accounts_whose_owners_are_read_are_bounded`): the same tables, the same answers", () => {
        const installed = [
            pkg("root", "tokens2", "r-tokens2"),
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
        expect(allowedVerifiers("ethbridge", "bridgeco", installed, owners({ "verify-btc": "bridgeco", tokens2: "bridgeco" }))).toEqual(["ethbridge"]);

        // The bound.
        const names = Array.from({ length: 40 }, (_, i) => `acct${String(i).padStart(2, "0")}`);
        const big = [pkg("owner", ...names, "big")];
        const { accounts, more } = packageAccounts("big", "owner", big);
        expect(more).toBe(true);
        expect(accounts).toHaveLength(MAX_PACKAGE_ACCOUNTS);
        expect(accounts.at(-1)).toBe("acct31");
        const allowed = allowedVerifiers("big", "owner", big, owners(Object.fromEntries(names.map((name) => [name, "owner"]))));
        expect(allowed).toHaveLength(MAX_PACKAGE_ACCOUNTS + 1);
        expect(allowed.includes("acct31") && !allowed.includes("acct32")).toBe(true);
        expect(packageAccounts("ethbridge", "bridgeco", [pkg("bridgeco", "ethbridge", "verify-eth")])).toEqual({ accounts: ["verify-eth"], more: false });
    });

    /** A node that answers the three kinds of request from tables; every request is recorded. */
    const node = (world: { owner: Record<string, string>; pages: { owner: string; accounts: string[] }[][] }, asked: [string, string][] = []) => {
        const ask = async (service: string, query: string) => {
            asked.push([service, query]);
            if (service === "auth-delg") {
                const data: Record<string, unknown> = {};
                for (const m of query.matchAll(/(?:(\w+): )?owner\(account: "([^"]+)"\)/g)) data[m[1] ?? "owner"] = world.owner[m[2]] ? { owner: world.owner[m[2]] } : null;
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

    it("reads the app's owner, the installed packages until the app's is found, then the owners now in ONE request", async () => {
        const { ask, asked } = node({
            owner: { bridge: "root", bridgev: "root", sold: "mallory" },
            pages: [[pkg("root", "tokens2")], [pkg("root", "bridge", "bridgev", "sold")], [pkg("root", "never-read")]],
        });
        expect(await readVerifiers("bridge", ask)).toEqual(["bridge", "bridgev"]);
        expect(asked.map(([service]) => service)).toEqual(["auth-delg", "packages", "packages", "auth-delg"]);
        expect(asked[3][1]).toBe('query { a0: owner(account: "bridgev") { owner } a1: owner(account: "sold") { owner } }');
    });
    it("an app with no owner may name itself, and nothing more is asked", async () => {
        const { ask, asked } = node({ owner: {}, pages: [[pkg("root", "bridge", "bridgev")]] });
        expect(await readVerifiers("bridge", ask)).toEqual(["bridge"]);
        expect(asked).toHaveLength(1);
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
        // The owner was read, the packages were not: still no list.
        const half = async (service: string) => (service === "auth-delg" ? JSON.stringify({ data: { owner: { owner: "root" } } }) : undefined);
        expect(await readVerifiers("bridge", half)).toBeUndefined();
    });
    it("a name the chain lists that is not an account's is not put into a query (and so is not allowed)", async () => {
        const { ask, asked } = node({ owner: { bridge: "root", bridgev: "root" }, pages: [[pkg("root", "bridge", "bridgev", 'x") { owner } }')]] });
        expect(await readVerifiers("bridge", ask)).toEqual(["bridge", "bridgev"]);
        expect(asked.at(-1)![1]).toBe('query { a0: owner(account: "bridgev") { owner } }');
    });
});
