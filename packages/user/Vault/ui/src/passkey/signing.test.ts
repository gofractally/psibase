import { afterEach, describe, expect, it, vi } from "vitest";

import { accountNumber } from "./account-keys";
import { FILE_HEAD, FILE_HEADS, HOST_CHECKERS, fromHex, hashOfCode, headOfCase, packCheckers, toHex } from "./new-form.testkit";
import { askCheckers, askHead, cannotSignHere, claimChecker, noNewPasskey } from "./signing";

// THE SIGNING HEAD AS THE PAGE ASKS FOR IT (doc/consensus/claims.md, section 8): `GET /common/tapos/head` answers
// 67 packed bytes; the cases are those of doc/consensus/vectors/signed-transaction.json, read from the file.
describe("the node's signing head, asked by the page", () => {
    /** A node that answers `bytes` with `status`; `asked`: what each asking was made with. */
    const node = (bytes: Uint8Array, status = 200, asked: unknown[][] = []) =>
        vi.stubGlobal("fetch", async (...args: unknown[]) => {
            asked.push(args);
            return { ok: status >= 200 && status < 300, status, arrayBuffer: async () => Uint8Array.from(bytes).buffer };
        });
    afterEach(() => vi.unstubAllGlobals());

    for (const c of FILE_HEADS)
        it(`reads ${c.name} from the 67 bytes the node answers`, async () => {
            node(fromHex(c.packed));
            expect(await askHead()).toEqual(headOfCase(c));
        });

    it("asks this page's own host, once, and never a cache", async () => {
        const asked: unknown[][] = [];
        node(fromHex(FILE_HEADS[0].packed), 200, asked);
        await askHead();
        expect(asked).toEqual([["/common/tapos/head", { cache: "no-store" }]]);
    });

    it("says in its own words that the network did not answer, with the status (404: a chain with no head yet)", async () => {
        node(new TextEncoder().encode("Not Found"), 404);
        await expect(askHead()).rejects.toThrow("the network did not say where its chain is (404)");
    });

    it("takes no answer that is a byte short of a head", async () => {
        node(fromHex(FILE_HEADS[0].packed).slice(0, 66));
        await expect(askHead()).rejects.toThrow("not a packed signing head");
    });

    it("takes no answer that has a byte after the head", async () => {
        node(Uint8Array.of(...fromHex(FILE_HEADS[0].packed), 0));
        await expect(askHead()).rejects.toThrow("not a packed signing head");
    });
});

// WHICH CODE CHECKS A KEY NOW, AS THE PAGE ASKS FOR IT (gofractally/psibase#3275): `GET /common/checkers` of this
// page's own host, read with the shared library's reader (common-lib checkers.ts, held to its own vector file). The
// answers here are packed with psio's records (new-form.testkit.ts), another packer than that reader.
describe("which code checks a key now, asked by the page", () => {
    /** A host that answers `bytes` with `status`, as bytes; `asked`: what each asking was made with. */
    const host = (bytes: Uint8Array, status = 200, asked: unknown[][] = []) =>
        vi.stubGlobal("fetch", async (...args: unknown[]) => {
            asked.push(args);
            return new Response(bytes as BodyInit, { status, headers: { "Content-Type": "application/octet-stream" } });
        });
    afterEach(() => vi.unstubAllGlobals());

    it("reads the host's list, entry by entry in its order, from the bytes it answers; asked of this page's own host, once, as bytes, and never a cache", async () => {
        const asked: unknown[][] = [];
        host(packCheckers(HOST_CHECKERS), 200, asked);
        expect((await askCheckers()).map((c) => [c.account, toHex(c.codeHash)])).toEqual(HOST_CHECKERS.map((c) => [c.account, toHex(c.codeHash)]));
        expect(asked).toEqual([["/common/checkers", { cache: "no-store", headers: { Accept: "application/octet-stream" } }]]);
    });

    it("says in the library's words that the host did not answer: no such path (404), and any other status", async () => {
        host(new TextEncoder().encode("Not Found"), 404);
        await expect(askCheckers()).rejects.toThrow(/^this network does not say which code checks a key$/);
        host(packCheckers(HOST_CHECKERS), 502);
        await expect(askCheckers()).rejects.toThrow(/^the network did not say which code checks a key \(502\)$/);
    });

    it("takes no answer that is a byte short of a list", async () => {
        host(packCheckers(HOST_CHECKERS).slice(0, -1));
        await expect(askCheckers()).rejects.toThrow("not a packed list of checkers");
    });
});

describe("the 32 bytes by which a claim names the checker of a key no auth service has stored", () => {
    it("are the hash, whole, that the host's list has for the DEFAULT CHECKER ACCOUNT of the key's type: verify-k1 for secp256k1, verify-r1 for P-256", () => {
        expect(toHex(claimChecker(HOST_CHECKERS, "secp256k1"))).toBe(toHex(hashOfCode("the code verify-k1 holds")));
        expect(toHex(claimChecker(HOST_CHECKERS, "secp256r1"))).toBe(toHex(hashOfCode("the code verify-r1 holds")));
    });

    it("where the list has no entry for that account nothing stands in for it: neither another entry's hash nor the account's number", () => {
        // (A chain whose list names verify-k1 and verify-r1 and no checker of P-384 keys; and a chain with no key checker.)
        expect(() => claimChecker(HOST_CHECKERS, "secp384r1")).toThrow(/^this chain cannot check that type of key$/);
        expect(() => claimChecker([], "secp256k1")).toThrow(/^this chain cannot check that type of key$/);
        expect(() => claimChecker([{ account: accountNumber("verify-k1") + 1n, codeHash: hashOfCode("another's") }], "secp256k1")).toThrow(/^this chain cannot check that type of key$/);
    });
});

// THE EARLY CHECK (gofractally/psibase#3275): before a passkey is made for a new account, the page asks whether this
// network can check the account's key AT ALL. A check only: its answer is a code or nothing, never a hash, and each
// signing reads the list again by itself (signup.test.ts).
describe("before a passkey is made: can this network check an account's key at all (`cannotSignHere`)", () => {
    /** A host that answers `bytes` with `status`, as bytes; `asked`: how often it was asked. */
    const host = (bytes: Uint8Array, status = 200) => {
        const asked = { times: 0 };
        vi.stubGlobal("fetch", async () => (asked.times++, new Response(bytes as BodyInit, { status, headers: { "Content-Type": "application/octet-stream" } })));
        return asked;
    };
    afterEach(() => vi.unstubAllGlobals());
    const without = (name: string) => HOST_CHECKERS.filter((c) => c.account !== accountNumber(name));

    it("a host whose list has the entry of the account key's checker account: nothing stands in the way, asked once", async () => {
        const asked = host(packCheckers(HOST_CHECKERS));
        expect([await cannotSignHere(askCheckers), asked.times]).toEqual([undefined, 1]);
    });
    it("THE TYPE IS THE ACCOUNT KEY'S, as the signings use it (secp256k1): a list without that type's entry is `network-cannot`, whatever else it has; one that lacks only another type's is not", async () => {
        host(packCheckers(without("verify-k1")));
        expect(await cannotSignHere(askCheckers)).toBe("network-cannot");
        host(packCheckers(without("verify-r1")));
        expect(await cannotSignHere(askCheckers)).toBeUndefined();
    });
    it("a host with no such list (404) is `network-cannot`: pressing again does not mend it", async () => {
        host(new TextEncoder().encode("Not Found"), 404);
        expect(await cannotSignHere(askCheckers)).toBe("network-cannot");
    });
    it("a list that was not answered as it should be is `no-answer`: another status, a byte short, no answer at all", async () => {
        const said: unknown[] = [];
        host(packCheckers(HOST_CHECKERS), 502);
        said.push(await cannotSignHere(askCheckers));
        host(packCheckers(HOST_CHECKERS).slice(0, -1));
        said.push(await cannotSignHere(askCheckers));
        vi.stubGlobal("fetch", async () => {
            throw new TypeError("Failed to fetch");
        });
        said.push(await cannotSignHere(askCheckers));
        expect(said).toEqual(["no-answer", "no-answer", "no-answer"]);
    });

    // A ROAD THAT SIGNS ON THIS PAGE hands the check the reader of a head too (`headReader`, a file of its own): it is
    // asked for at the check, and the check waits for it.
    /** A reader of a head that comes, or does not; `times`: how often it was asked for. */
    const reader = (comes: boolean) => {
        const asked = { times: 0 };
        const ask = async () => {
            asked.times++;
            if (!comes) throw new TypeError("Failed to fetch dynamically imported module");
            return () => FILE_HEAD;
        };
        return { asked, ask };
    };
    it("WITH THE READER OF A HEAD HANDED IN: a list that can check the key and a reader that came, nothing stands in the way; the reader was asked for, once", async () => {
        host(packCheckers(HOST_CHECKERS));
        const { ask, asked } = reader(true);
        expect([await cannotSignHere(askCheckers, ask), asked.times]).toEqual([undefined, 1]);
    });
    it("a reader that DID NOT COME is `no-answer`, though the list can check the key", async () => {
        host(packCheckers(HOST_CHECKERS));
        expect(await cannotSignHere(askCheckers, reader(false).ask)).toBe("no-answer");
    });
    it("a list that cannot check the key at all keeps ITS code where the reader did not come either: pressing again does not mend it", async () => {
        host(packCheckers(without("verify-k1")));
        expect(await cannotSignHere(askCheckers, reader(false).ask)).toBe("network-cannot");
    });
});

// THE SIGN-IN PAGE'S ROAD (`do=create`): a NEW account's passkey is held to the same early check, and what stands in
// its way goes back to the sign-in page as `pk_error`, the code as it is (that page has its sentence:
// Supervisor ui sign-in/passkey.ts `takeReturn`).
describe("the sign-in page's road: what the visitor is sent back with instead of a new account's passkey (`noNewPasskey`)", () => {
    /** A list that is `answered` (or thrown) at each asking; `times`: how often it was asked. */
    const lists = (answered: () => ReturnType<typeof askCheckers>) => {
        const asked = { times: 0 };
        return { asked, ask: () => (asked.times++, answered()) };
    };
    it("a new account, a list that can check its key: nothing, and the passkey is made", async () => {
        const { ask, asked } = lists(async () => HOST_CHECKERS);
        expect([await noNewPasskey(true, ask), asked.times]).toEqual([undefined, 1]);
    });
    it("a new account where the key cannot be checked: the code, as `pk_error` and nothing beside it", async () => {
        expect(await noNewPasskey(true, lists(async () => []).ask)).toEqual({ pk_error: "network-cannot" });
        const unanswered = lists(async () => {
            throw new TypeError("Failed to fetch");
        });
        expect(await noNewPasskey(true, unanswered.ask)).toEqual({ pk_error: "no-answer" });
    });
    it("a passkey for an account that exists is not held to it: the list is not even asked", async () => {
        const { ask, asked } = lists(async () => []);
        expect([await noNewPasskey(false, ask), asked.times]).toEqual([undefined, 0]);
    });
});
