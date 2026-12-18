// @vitest-environment node
import { describe, expect, it } from "vitest";
import vectors from "../../../../../doc/consensus/vectors/account-names.json";
import { accountResolver } from "../../../../shared-ui/lib/account-resolver";
import { accountName, accountNumber, accountNumberFromString } from "../../../CommonApi/common/packages/common-lib/src/account-number";

// "#" and 13 characters of lower-case RFC 4648 base32: the number big-endian, the first character its top 4 bits.
// (Written apart from the coder's own.)
const base32 = (id: bigint) => "#" + Array.from({ length: 13 }, (_, i) => "abcdefghijklmnopqrstuvwxyz234567"[Number((id >> BigInt(60 - 5 * i)) & 31n)]).join("");

describe("AccountNumber", () => {
    // The rows every coder reads (written by rust/psibase_names; the C++ and Python readers check the same file).
    // THE FAULT this keeps out: this coder giving another number than the node's for some class of name.
    it("agrees with the shared vector file: names, numbers with no spelling, and refused texts", () => {
        expect(vectors.names.length).toBeGreaterThan(400);
        for (const row of vectors.names) {
            const id = BigInt(row.number);
            expect(accountNumberFromString(row.name), row.name).toBe(id);
            expect(accountName(id), row.name).toBe(row.text);
            expect(accountNumberFromString(row.text), row.text).toBe(id);
            expect(id >> 63n === 1n, row.name).toBe(row.hashed);
            if (!row.name.includes("+")) expect(accountNumber(row.name), row.name).toBe(id);
        }
        for (const row of vectors.numbers) {
            expect(accountName(BigInt(row.number)), row.hex).toBe(row.text);
            expect(accountNumberFromString(row.text), row.text).toBe(BigInt(row.number));
        }
        for (const text of vectors.refused) expect(accountNumberFromString(text), JSON.stringify(text)).toBe(0n);
    });

    it("shares the arithmetic and raw SeaHash wire vectors, through all 255 subaccounts", () => {
        const cases: [string, bigint][] = [
            ["0", 0x73f0000000000000n],
            ["accounts", 0x0b1f639e7d000000n],
            ["x-signup", 0x7e1e363b1c660000n],
            ["0ff1cia1", 0x7402337a06178e00n], // exactly 55 bits
            ["0ff1ciai", 0xb196094bd0f1eb00n], // 56 bits
            ["abcdefghijklmnopqrstuvwx", 0x866c01c5bde3a700n],
        ];
        for (const [name, id] of cases) {
            expect(accountNumber(name)).toBe(id);
            const base = id >> 63n ? base32(id) : name;
            for (let sub = 0n; sub <= 255n; ++sub) {
                const suffix = sub ? "+" + sub : "";
                expect(accountName(id | sub)).toBe(base + suffix);
                expect(accountNumberFromString(base + suffix)).toBe(id | sub);
                expect(accountNumberFromString(name + suffix)).toBe(id | sub);
            }
        }
    });

    it("keeps wire syntax out of names, rejects invalid subaccounts and malformed IDs", () => {
        for (const text of ["", "ALICE", "a--b", "-a", "a-", "a ", "猫", "a".repeat(25), "+1", "alice+0", "alice+01", "alice+256",
            "alice+", "a+1+1", "#aaaaaaaaaaaaa", "#iaaaaaaaaaaab", "#8000000000000F00", "#8000"]) {
            expect(accountNumberFromString(text)).toBe(0n);
        }
        expect(accountNumber("alice+1")).toBe(0n);
        expect(accountNumber("#iaaaaaaaaaaaa")).toBe(0n);
        for (const bad of [-1n, 0n, 1n << 64n]) expect(accountName(bad)).toBe("");
    });

    it("writes a malformed ID in hex, which parses back, and refuses the hex of a spelled ID", () => {
        const cases: [bigint, string][] = [
            [1n, "#aaaaaaaaaaaaa+1"],
            [256n, "#aaaaaaaaaaaia"],
            [0x09178f0000000107n, "#asf4paaaaaaia+7"],
            [(1n << 63n) - 1n, "#h7777777777ya+255"],
        ];
        for (const [id, text] of cases) {
            expect(accountName(id)).toBe(text);
            expect(accountNumberFromString(text)).toBe(id);
        }
        for (const text of ["#asf4paaaaaaaa", "#asf4paaaaaaaa+7", "#awh3dtz6qaaaa"]) expect(accountNumberFromString(text)).toBe(0n);
    });
});

describe("account display", () => {
    it("resolves only missing bases in batches, retaining the suffix and the block of the answer", async () => {
        const names = Array.from({ length: 129 }, (_, i) => "abcdefghijklmnopqrst-" + i);
        const ids = names.map(accountNumber);
        const directory = new Map(names.map((name, index) => [accountName(ids[index]), name]));
        const sizes: number[] = [];
        const resolve = accountResolver(async (query, block) => {
            expect(block).toBe(999);
            const batch = JSON.parse(query.slice(query.indexOf("["), query.indexOf("]") + 1)) as string[];
            sizes.push(batch.length);
            return batch.map((id) => directory.get(id));
        });
        expect(resolve((nameOf) => nameOf(accountNumber("alice")))).toBe("alice");
        const render = (nameOf: (id: bigint) => string) => [...ids, ids[1] | 255n].map(nameOf);
        expect(await resolve(render, 999)).toEqual([...names, names[1] + "+255"]);
        expect(sizes).toEqual([64, 64, 1]);
        expect(resolve(render)).toEqual([...names, names[1] + "+255"]);
    });
    it("never treats an unverified spelling, missing row or diagnostic string as an identity", async () => {
        const id = accountNumber("abcdefghijklmnopqrstuvwx");
        for (const answer of [null, [], [null], ["alice"], [accountName(id)]]) {
            const resolve = accountResolver(async () => answer);
            await expect(resolve((nameOf) => nameOf(id))).rejects.toThrow();
        }
    });
});
