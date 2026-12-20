// What the page-load scripts make of the accounts the chain printed
// (names.mjs), with a name of each kind: `tkbznonku` is hashed, and the
// chain prints its number, `#lahl5g6q6hxia`; `tkaghnhqw` is readable, and
// the chain prints the name. (The same pair is pinned on the Rust side:
// packages/user/Tokens/core/src/name.rs.) The traces and rows below are
// written by hand as the chain prints them: they are what the scripts are
// given, and the names are what the scripts hold.
//
//   npm test            (or: node --test names.test.mjs)
import assert from "node:assert/strict";
import { test } from "node:test";

import { printedAs, returned, rowsOf } from "./names.mjs";

const KINDS = [
    { kind: "hashed", name: "tkbznonku", printed: "#lahl5g6q6hxia" },
    { kind: "readable", name: "tkaghnhqw", printed: "tkaghnhqw" },
];
// Two other accounts as the chain prints them: one hashed, one readable.
const OTHER = "#keqbxehugrmya";
const THIRD = "prod";

// ---------------------------------------------------------------- a trace
// One action of a trace as `psibase push --trace json` prints it: with
// `retval` where the action returned something the schema describes, with
// `rawRetval` where it returned nothing.
const called = (sender, method, result, inner = []) => ({
    action: { sender, service: "tokens", method, data: {} },
    ...(result === undefined ? { rawRetval: "" } : { retval: result }),
    innerTraces: [{ inner: { ConsoleTrace: { console: "" } } }, ...inner.map((ActionTrace) => ({ inner: { ActionTrace } }))],
    totalTime: 81000,
    error: null,
});
const traceOf = (...actionTraces) => ({ actionTraces, error: null });

for (const { kind, name, printed } of KINDS) {
    test(`a ${kind} sender's action is found in the trace, and what it returned is given`, () => {
        assert.equal(returned(traceOf(called(printed, "create", 7)), name, "create"), 7);
    });

    test(`${kind} sender: the same action of another account is not taken for it, and nothing is given where it made none`, () => {
        // (A trace has other calls of the same method in it.)
        const withIts = traceOf(called(OTHER, "create", 3), called(THIRD, "create", 4), called(printed, "create", 7));
        const without = traceOf(called(OTHER, "create", 3), called(THIRD, "create", 4));
        assert.deepEqual([returned(withIts, name, "create"), returned(without, name, "create")], [7, undefined]);
    });

    test(`${kind} sender: another action of its own is not taken for the one asked`, () => {
        const mintFirst = traceOf(called(printed, "mint", 5), called(printed, "create", 7));
        const createFirst = traceOf(called(printed, "create", 7), called(printed, "mint", 5));
        assert.deepEqual([returned(mintFirst, name, "create"), returned(createFirst, name, "mint")], [7, 5]);
    });

    test(`${kind} sender: an action called inside another is found`, () => {
        const trace = traceOf(called(OTHER, "buy", undefined, [called(printed, "create", 9)]));
        assert.equal(returned(trace, name, "create"), 9);
    });

    test(`${kind} sender: an action that returned null is passed over for the first that returned something`, () => {
        const trace = traceOf(called(printed, "create", null), called(printed, "create", 4), called(printed, "create", 8));
        assert.equal(returned(trace, name, "create"), 4);
    });
}

test("what is no account's name is refused, and never read as the account the chain prints as nothing", () => {
    // (The chain prints "no account" as the empty text: the sender of the one action of a trace that was cut.)
    const nobody = traceOf(called("", "create", 9));
    const letThrough = [];
    for (const text of ["", "Tkbznonku", "tkbznonku+1", "#lahl5g6q6hxia", undefined])
        for (const [what, ask] of [
            ["printedAs", () => printedAs(text)],
            ["returned", () => returned(nobody, text, "create")],
            ["rowsOf", () => rowsOf(text)],
        ]) {
            let said;
            try {
                said = `gave ${JSON.stringify(ask())}`;
            } catch (e) {
                said = /is not an account's name/.test(e.message) ? null : `failed with "${e.message}"`;
            }
            if (said) letThrough.push(`${what} of ${JSON.stringify(text)} ${said}`);
        }
    assert.deepEqual(letThrough, []);
});

// ---------------------------------------------------------------- the token service's rows
// An address as the query answers it. Kinds: 0 none, 1 a transfer that waits, 2 unissued (trustee and beneficiary the
// token's issuer), 16 up the trustee's own.
const at = (trustee, beneficiary, kind = 0) => ({ trustee, beneficiary, kind, tag: "0" });
const own = (account) => at(account, account);
const row = (tokenId, address) => ({ tokenId, ...address, amount: "100", terms: 4 });
const moved = (from, to) => ({ tokenId: 1, from, to, amount: "5" });

for (const { kind, name, printed } of KINDS) {
    test(`a ${kind} account's own balances are the rows of kind 0 it is the trustee of, and no other row`, () => {
        const rows = [
            row(1, own(printed)),
            row(2, at(OTHER, printed, 1)), // waits for the account
            row(3, at(OTHER, printed)), // held for the account by another, under kind 0
            row(4, at(printed, printed, 16)), // a pocket of its own
            row(5, own(printed)),
        ];
        assert.deepEqual(rows.filter(rowsOf(name).ownBalance).map((r) => r.tokenId), [1, 5]);
    });

    test(`a ${kind} account's transfers are told apart: left, came, between its own addresses, other`, () => {
        const { direction } = rowsOf(name);
        assert.deepEqual(
            [
                moved(own(printed), own(OTHER)),
                moved(own(OTHER), own(printed)),
                // Sent to an account that does not accept: it waits at an address the sender is the trustee of.
                moved(own(printed), at(printed, OTHER, 1)),
                // Sent by another and waiting for the account: the account is only the beneficiary there.
                moved(own(OTHER), at(OTHER, printed, 1)),
                // Taken by the account's trustee out of what it holds for the account: again only the beneficiary.
                moved(at(OTHER, printed, 16), own(THIRD)),
                // A mint by the account: out of the unissued address of a token it issues.
                moved(at(printed, printed, 2), own(printed)),
                moved(own(OTHER), own(THIRD)),
            ].map(direction),
            ["left the account's", "came to the account's", "between the account's addresses", "came to the account's", "left the account's", "between the account's addresses", "other"],
        );
    });

    test(`a ${kind} account is not counted among the other accounts of its own transfers`, () => {
        const { others } = rowsOf(name);
        assert.deepEqual(
            [
                moved(own(printed), own(OTHER)),
                moved(at(THIRD, printed, 16), at(printed, OTHER, 1)),
                moved(own(printed), at(printed, printed, 16)),
                // (An address that names no account, which the chain prints as the empty text, names no other account either.)
                moved(at("", "", 2), own(printed)),
            ].map(others),
            [[OTHER, OTHER], [THIRD, OTHER], [], []],
        );
    });
}
