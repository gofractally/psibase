// WHAT CHECKS A KEY, AS AUTH-SIG'S OWN PAGE SAYS IT ("Sign-in & security"), drawn in happy-dom: the account page's
// own module (packages/system/AuthSig/ui/site/main.js) as it is, over auth-sig's own reads
// (packages/system/AuthSig/ui/site/security-data.js) as they are. Those two have no package of their own to hold a
// test; in this file the page is auth-sig's (its tabs, a person's own account) and `/security-data.js` is the real one.
//
// A KEY'S CHECKER IS A HASH, NEVER A NAME (gofractally/psibase#3275): the plugin hands the page the 32 bytes of the
// hash of the code that checks the key's signatures (`checker`) and, FOR SHOWING ONLY, the account that holds that
// code now (`checker-account`; none: no checker account holds it any more). Held here:
// - behind a card's Details the line is "Checked by": the account's name where there is one, and otherwise that no
//   checker account holds the code any more, with the hash's first four groups of four digits and "…";
// - a press on those digits puts the whole hash in their place, and another its beginning again;
// - none of it is on the tab while every Details is closed;
// - a key that comes without a hash of 32 bytes is not shown at all.
/* eslint-disable @typescript-eslint/no-explicit-any */
import fs from "node:fs";
import path from "node:path";

import { beforeAll, describe, expect, it, vi } from "vitest";

import { world } from "./world";

vi.mock("./page-config.stand-in", () => ({ config: { tabs: ["security", "people", "waiting"], shared: false } }));
vi.mock("./security-data.stand-in", async () => await import("../../../../AuthSig/ui/site/security-data.js" as string));

const security = (await import("../../../../AuthSig/ui/site/security-data.js" as string)) as { record: (account: string) => Promise<any> };

const ME = "erin";
const PEM = "-----BEGIN PUBLIC KEY-----\nMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEq1w2e3r4t5y6u7i8o9p0\nAbCdEfGhIjKl==\n-----END PUBLIC KEY-----\n";
/** The hash of the code verify-k1 holds (doc/consensus/vectors/checkers.json, the first of its list of the default checkers: read, not copied). */
const DEFAULTS = "the default checker of each key type (verify-k1, verify-r1, verify-384) with the three hashes";
const LISTS = (JSON.parse(fs.readFileSync(path.resolve(__dirname, "../../../../../../doc/consensus/vectors/checkers.json"), "utf8")) as { cases: { name: string; entries: { codeHash: string }[] }[] }).cases;
const HASH = Uint8Array.from(LISTS.find((c) => c.name === DEFAULTS)!.entries[0]!.codeHash.match(/../g)!, (pair) => parseInt(pair, 16));
/** A hash no checker account holds: the bytes 1 to 32, made up here. In fours, its beginning and all of it. */
const NOBODYS = Uint8Array.from({ length: 32 }, (_, at) => at + 1);
const BEGINNING = "0102 0304 0506 0708 …";
const WHOLE = "0102 0304 0506 0708 090a 0b0c 0d0e 0f10 1112 1314 1516 1718 191a 1b1c 1d1e 1f20";
/** A key as the plugin hands it (auth-sig:plugin/queries `key-info`, as the supervisor gives a record to a page). */
const key = (over: Record<string, unknown>) => ({ key: PEM, checker: HASH, checkerAccount: "verify-k1", seq: 3n, ...over });
/** The account's record as the plugin hands it (`account-status`): its sign-in key's code is held by a checker account, its owner key's by none. */
const status = (over: Record<string, unknown> = {}) => ({
    account: ME,
    owner: key({ checker: NOBODYS, checkerAccount: undefined, seq: 1n }),
    active: key({}),
    partner: "bob",
    pauseSeconds: 86400,
    freezeSeconds: 604800,
    state: "normal",
    stateSince: undefined,
    stateUntil: undefined,
    pending: undefined,
    recoveryRequests: [],
    ...over,
});
let answered = status();
const serve = () => {
    world.preLoadPlugins = async () => {};
    world.read = async () => undefined;
    world.functionCall = async (call) => (call.method === "get-status" ? answered : []);
};
const settle = async () => {
    for (let i = 0; i < 8; i++) await new Promise((done) => setTimeout(done, 0));
};
const page = () => document.getElementById("page")!;
/** The rows of a card's Details as they stand: what each is called and what it says. */
const rows = (card: string) => [...page().querySelectorAll(`[data-card="${card}"] .disc .inner tr`)].map((row) => [...row.children].map((cell) => cell.textContent));
/** The same, with the card's Details pressed first. */
const details = async (card: string) => {
    page().querySelector<HTMLButtonElement>(`[data-card="${card}"] .disc button.sum`)!.click();
    await settle();
    return rows(card);
};

beforeAll(async () => {
    document.body.innerHTML = `<div class="frame"><div class="acct-page tabbed" id="page"></div></div>`;
    world.hooks = { nameOf: (account: string) => account };
    serve();
    location.hash = "#/security";
    await import("../../../../AuthSig/ui/site/main.js" as string);
    await settle();
    world.change(ME);
    await settle();
});

describe("what checks a key, on auth-sig's own page", () => {
    it("is not on the tab while every Details is closed: no label, no name, no hash", () => {
        expect(page().querySelectorAll('[data-card="sign-in-key"], [data-card="owner-key"]')).toHaveLength(2);
        expect(page().querySelector("#tab")!.textContent).not.toMatch(/Checked by|verify-k1|0102/);
    });

    it("behind Details is \"Checked by\": the account that holds the code now, by the name it was handed for showing, and nothing to press", async () => {
        expect(await details("sign-in-key")).toEqual([["Key", "ends EfGhIjKl"], ["Checked by", "verify-k1"], ["Sequence", "3"]]);
        expect(page().querySelectorAll('[data-card="sign-in-key"] .disc .inner button')).toHaveLength(0);
    });

    it("where no checker account holds the code any more, says so, with the hash's first four groups of four digits and \"…\": NOT ALL SIXTEEN; a press on them puts THE WHOLE HASH in their place, where it stays when the page draws again, and another press its beginning again", async () => {
        const SAID = "code that no checker account holds any more · ";
        const hash = () => page().querySelector<HTMLButtonElement>('[data-card="owner-key"] .disc .inner button')!;
        const shown = () => [hash().getAttribute("aria-expanded"), hash().textContent, rows("owner-key")];
        expect(await details("owner-key")).toEqual([["Key", "ends EfGhIjKl"], ["Checked by", `${SAID}▸ ${BEGINNING}`], ["Sequence", "1"]]);
        expect(shown().slice(0, 2)).toEqual(["false", `▸ ${BEGINNING}`]);
        hash().click();
        await settle();
        expect(shown()).toEqual(["true", `▾ ${WHOLE}`, [["Key", "ends EfGhIjKl"], ["Checked by", `${SAID}▾ ${WHOLE}`], ["Sequence", "1"]]]);
        // (What a person opened stays open when the page reads and draws again, as a card's Details does.)
        const drawnBefore = hash();
        window.dispatchEvent(new Event("hashchange"));
        await settle();
        expect([hash() === drawnBefore, ...shown().slice(0, 2)]).toEqual([false, "true", `▾ ${WHOLE}`]);
        hash().click();
        await settle();
        expect(shown()).toEqual(["false", `▸ ${BEGINNING}`, [["Key", "ends EfGhIjKl"], ["Checked by", `${SAID}▸ ${BEGINNING}`], ["Sequence", "1"]]]);
    });

    it("a key that comes without a hash of 32 bytes is not shown: the record is not read; the first eight bytes of one, the form that left, are no hash", async () => {
        for (const checker of [undefined, HASH.subarray(0, 8), HASH.subarray(1), Uint8Array.of(...HASH, 0)]) {
            answered = status({ active: key({ checker }) });
            await expect(security.record(ME), String(checker?.length)).rejects.toThrow("a key's checker is the 32 bytes of a hash");
        }
        answered = status();
    });
});
