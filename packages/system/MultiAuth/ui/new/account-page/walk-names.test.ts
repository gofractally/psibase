// THE NAMES THE NODE WALKS DRAW (../../e2e/free-name.mjs, which ../../e2e/walk-lib.mjs hands to the walks as
// `freeName`). An account's number keeps the name's spelling only where the name's code fits it; any other name is
// stored HASHED and its number reads back as `#` and 13 characters (long names, gofractally/psibase#2608). A walk's
// names are readable unless it is asked otherwise:
//   HASHED_USER=1     the walk's second person (drawn under "w2") has a name that is stored hashed;
//   HASHED_ACCOUNT=1  the walk's shared accounts (drawn under "sa", "sb", "sc", "sd") have, and are ten characters.
// What is held here is the DRAW, against the tree's own coder (packages/shared-ui/lib/account-codec.ts): the walks
// themselves need a node.
import { describe, expect, it } from "vitest";

import { accountName, accountNumber } from "../../../../../shared-ui/lib/account-codec";

const { freeName } = (await import("../../e2e/free-name.mjs" as string)) as { freeName: (prefix: string, env?: Record<string, string | undefined>) => string };

/** The prefixes the walks draw under: the two people, the four shared accounts, and an account nobody makes. */
const [PEOPLE, ACCOUNTS, OTHER] = [["w1", "w2"], ["sa", "sb", "sc", "sd"], ["gh"]];
/** Whether the coder gives the name back from its number; where it does not, the number reads `#` and 13 characters. */
const readsBack = (name: string) => accountName(accountNumber(name)) === name;
/** Forty names under each of `prefixes`, with the walk asked `env`: which of them read back. */
const drawn = (prefixes: string[], env: Record<string, string | undefined>) => prefixes.flatMap((prefix) => Array.from({ length: 40 }, () => freeName(prefix, env)));
const kinds = (prefixes: string[], env: Record<string, string | undefined>) => [...new Set(drawn(prefixes, env).map(readsBack))];
const READABLE = [true];
const HASHED = [false];

describe("the names a walk draws", () => {
    it("are readable, every one, where the walk asks for nothing", () => {
        expect(kinds([...PEOPLE, ...ACCOUNTS, ...OTHER], {})).toEqual(READABLE);
    });

    it("HASHED_USER=1: the second person's name is stored hashed, and nobody else's and no account's is", () => {
        const env = { HASHED_USER: "1" };
        expect(kinds(["w2"], env)).toEqual(HASHED);
        expect(kinds(["w1", ...ACCOUNTS, ...OTHER], env)).toEqual(READABLE);
    });

    it("HASHED_ACCOUNT=1: the shared accounts' names are stored hashed, each of the four, and no person's is", () => {
        const env = { HASHED_ACCOUNT: "1" };
        for (const account of ACCOUNTS) expect(kinds([account], env), account).toEqual(HASHED);
        expect(kinds([...PEOPLE, ...OTHER], env)).toEqual(READABLE);
    });

    it("both: the second person and the shared accounts, and the first person stays readable", () => {
        const env = { HASHED_USER: "1", HASHED_ACCOUNT: "1" };
        expect(kinds(["w2", ...ACCOUNTS], env)).toEqual(HASHED);
        expect(kinds(["w1", ...OTHER], env)).toEqual(READABLE);
    });

    it("a switch is on only as `1`", () => {
        for (const off of ["0", "", "no", undefined]) expect(kinds([...PEOPLE, ...ACCOUNTS], { HASHED_USER: off, HASHED_ACCOUNT: off }), String(off)).toEqual(READABLE);
    });

    it("are of one shape: the prefix, letters, two digits; eight characters, and ten for a shared account's that is to be stored hashed (of eight under `sa` none is)", () => {
        const eight = (prefix: string) => new RegExp(`^${prefix}[a-z]{4}[0-9]{2}$`);
        const ten = (prefix: string) => new RegExp(`^${prefix}[a-z]{6}[0-9]{2}$`);
        for (const prefix of [...PEOPLE, ...ACCOUNTS, ...OTHER]) for (const name of drawn([prefix], {})) expect(name, prefix).toMatch(eight(prefix));
        const env = { HASHED_USER: "1", HASHED_ACCOUNT: "1" };
        for (const prefix of PEOPLE) for (const name of drawn([prefix], env)) expect(name, prefix).toMatch(eight(prefix));
        for (const prefix of ACCOUNTS) for (const name of drawn([prefix], env)) expect(name, prefix).toMatch(ten(prefix));
        // (What the number of such a name reads back as: `#` and 13 characters.)
        for (const name of drawn(["w2", "sa"], env)) expect(accountName(accountNumber(name)), name).toMatch(/^#[a-z2-7]{13}$/);
    });
});
