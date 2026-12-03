// The statement that an app is entered as an account whose grant its pages
// already hold (enter/statement.ts): its bytes, and what is not read as one.
import { describe, expect, it } from "vitest";

import { signDigest, signedBy } from "../keystore-codec";
import { decodeStatement, digestOf, encodeStatement, isStatement, statedBytes, transitOf } from "./statement";
import { fromB64Url, toB64Url } from "./transport";

const key = { curve: "k1" as const, secret: new Uint8Array(32).fill(7) };
const other = { curve: "k1" as const, secret: new Uint8Array(32).fill(9) };
const stated = { chainId: new Uint8Array(32).fill(3), app: "tokens2", account: "alice", nonce: new Uint8Array(16).fill(5), time: 1_800_000_000 };

const make = async (s = stated, by = key) => {
    const bytes = statedBytes(s);
    return encodeStatement(bytes, signDigest(by, await digestOf(bytes)));
};

describe("a statement that an app is entered as an account", () => {
    it("is 142 bytes and the two names, told from a sealed grant by its first characters, and reads back", async () => {
        const statement = await make();
        expect(isStatement(statement)).toBe(true);
        expect(isStatement(toB64Url(Uint8Array.of(1, 2, 3)))).toBe(false);
        expect(statement).toMatch(/^s1\.[A-Za-z0-9_-]+$/);
        expect(fromB64Url(statement.slice(3)).length).toBe(142 + "tokens2".length + "alice".length);
        const back = decodeStatement(statement)!;
        expect(back.stated).toEqual(stated);
        expect(signedBy(key, await digestOf(back.signed), back.signature)).toBe(true);
        expect(signedBy(other, await digestOf(back.signed), back.signature)).toBe(false);
        // The longest names: within what an address fragment and the node's slot carry.
        const long = await make({ ...stated, app: "a".repeat(18), account: "b".repeat(18) });
        expect(long.length).toBe(3 + 238);
        expect(await transitOf(long)).toMatch(/^s1\.[A-Za-z0-9_-]{43}$/);
    });
    it("ANOTHER ACCOUNT PUT IN ITS PLACE is still read, and is not signed by the key: the account is inside what is signed", async () => {
        const bytes = fromB64Url((await make()).slice(3));
        const at = 20 + 32 + 1 + "tokens2".length + 1;
        bytes.set(new TextEncoder().encode("carol"), at);
        const changed = decodeStatement(`s1.${toB64Url(bytes)}`)!;
        expect(changed.stated.account).toBe("carol");
        expect(signedBy(key, await digestOf(changed.signed), changed.signature)).toBe(false);
    });
    it("is not read when it is anything else: cut short, with more after it, another head, a name that is not one", async () => {
        const statement = await make();
        const bytes = fromB64Url(statement.slice(3));
        expect(decodeStatement(`s1.${toB64Url(bytes.slice(0, -1))}`)).toBeUndefined();
        expect(decodeStatement(`s1.${toB64Url(Uint8Array.of(...bytes, 0))}`)).toBeUndefined();
        const head = bytes.slice();
        head[18] = 0x32; // "v2"
        expect(decodeStatement(`s1.${toB64Url(head)}`)).toBeUndefined();
        const name = bytes.slice();
        name[20 + 32 + 1] = 0x41; // "Tokens2"
        expect(decodeStatement(`s1.${toB64Url(name)}`)).toBeUndefined();
        expect(decodeStatement("s1.")).toBeUndefined();
        expect(decodeStatement("s1.****")).toBeUndefined();
        expect(decodeStatement(statement.slice(3))).toBeUndefined();
        expect(() => statedBytes({ ...stated, account: "Not A Name" })).toThrow();
    });
});
