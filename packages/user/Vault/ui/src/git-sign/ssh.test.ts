import { bytesToHex, utf8ToBytes } from "@noble/hashes/utils";
import { describe, expect, it } from "vitest";

import { accountNumber } from "../derive";
import { type GitReview, gitAnswer, reviewPayload } from "./ssh";

const chain = new Uint8Array(32).fill(0xc4);
const p = new Uint8Array(32).fill(42);
const alice = accountNumber("alice");
const id = "a".repeat(40);
const who = "Test <test@example.org> 100 +0000";
const commit =
    "tree " + id + "\nauthor " + who + "\ncommitter " + who + "\n\nA commit.\n";
const tag =
    "object " + id + "\ntype commit\ntag v1\ntagger " + who + "\n\nRelease\n";
const hex = (s: string) => bytesToHex(utf8ToBytes(s));
const expected =
    "ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBEE0PkcGEQicNEtgkZFel81alFHeQUjPnI4DF61q/53gL4DbZBEd+fdEwrY35MlGYgc2+Jp4F3H9KskHUWxwuU0=";
const signature =
    "-----BEGIN SSH SIGNATURE-----\nU1NIU0lHAAAAAQAAAGgAAAATZWNkc2Etc2hhMi1uaXN0cDI1NgAAAAhuaXN0cDI1NgAAAE\nEEQTQ+RwYRCJw0S2CRkV6XzVqUUd5BSM+cjgMXrWr/neAvgNtkER3590TCtjfkyUZiBzb4\nmngXcf0qyQdRbHC5TQAAAANnaXQAAAAAAAAABnNoYTUxMgAAAGQAAAATZWNkc2Etc2hhMi\n1uaXN0cDI1NgAAAEkAAAAhAJJCD7ODQARaWzGBY7WcnVb+NbdKWd4Ln+e66b4zCSc1AAAA\nIGFJgfjrOeRv6GgYIaA9bvRIk7mQzLYy5mpomWGHpPo+\n-----END SSH SIGNATURE-----\n";
const review: GitReview = {
    expected,
    app: "pside",
    account: "alice",
    chain: bytesToHex(chain),
    kind: "commit",
    repository: "example/test",
    payload: hex(commit),
};

describe("Vault Git SSH signatures", () => {
    it("matches the Rust/OpenSSH commit vector including the armor", () => {
        expect(gitAnswer(p, chain, alice)).toBe(expected);
        expect(gitAnswer(p, chain, alice, review)).toBe(signature);
        expect(
            gitAnswer(p, chain, alice, {
                ...review,
                kind: "tag",
                payload: hex(tag),
            }),
        ).toMatch(/^-----BEGIN SSH SIGNATURE/);
    });
    it("fails closed on a different chain, account or key", () => {
        expect(() => gitAnswer(p, new Uint8Array(32), alice, review)).toThrow();
        expect(() =>
            gitAnswer(p, chain, accountNumber("bob"), review),
        ).toThrow();
        expect(() =>
            gitAnswer(p, chain, alice, { ...review, expected: "some key" }),
        ).toThrow();
    });
    it("refuses digests, controls, signed objects and malformed or ambiguous headers", () => {
        for (const s of [
            id,
            tag,
            commit + "\u001b\n",
            "\ufeff" + commit,
            commit + "\u202e\n",
            commit + "-----BEGIN SSH SIGNATURE-----\n",
            commit.replace("tree", "blob"),
            commit.replace("committer", "author"),
            commit.replace("author", "parent bad\nauthor"),
        ]) {
            expect(() =>
                gitAnswer(p, chain, alice, { ...review, payload: hex(s) }),
            ).toThrow();
        }
        expect(() => reviewPayload({ ...review, kind: "tag" })).toThrow();
        expect(() =>
            reviewPayload({
                ...review,
                kind: "tag",
                payload: hex(tag.replace("v1", "../tag")),
            }),
        ).toThrow();
        expect(() =>
            reviewPayload({ ...review, repository: "bad\nrepo" }),
        ).toThrow();
    });
});
