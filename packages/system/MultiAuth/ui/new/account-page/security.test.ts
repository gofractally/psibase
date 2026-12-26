// WHAT CHECKS A KEY, AS AUTH-SIG'S OWN PAGE SAYS IT ("Sign-in & security"), drawn in happy-dom: the account page's
// own module (packages/system/AuthSig/ui/site/main.js) as it is, over auth-sig's own reads
// (packages/system/AuthSig/ui/site/security-data.js) as they are. Those two have no package of their own to hold a
// test; in this file the page is auth-sig's (its tabs, a person's own account) and `/security-data.js` is the real one.
//
// A KEY'S CHECKER IS 8 BYTES, NEVER A NAME (gofractally/psibase#3275): the plugin hands the page the id of the code
// that checks the key's signatures (`checker`) and, FOR SHOWING ONLY, the account that holds that code now
// (`checker-account`; none: no checker account holds it any more). Held here:
// - behind a card's Details the line is "Checked by": the account's name where there is one, and otherwise that no
//   checker account holds the code any more, with the id in fours;
// - none of it is on the tab while every Details is closed;
// - a key that comes without an id of 8 bytes is not shown at all.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeAll, describe, expect, it, vi } from "vitest";

import { world } from "./world";

vi.mock("./page-config.stand-in", () => ({ config: { tabs: ["security", "people", "waiting"], shared: false } }));
vi.mock("./security-data.stand-in", async () => await import("../../../../AuthSig/ui/site/security-data.js" as string));

const security = (await import("../../../../AuthSig/ui/site/security-data.js" as string)) as { record: (account: string) => Promise<any> };

const ME = "erin";
const PEM = "-----BEGIN PUBLIC KEY-----\nMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEq1w2e3r4t5y6u7i8o9p0\nAbCdEfGhIjKl==\n-----END PUBLIC KEY-----\n";
/** A key as the plugin hands it (auth-sig:plugin/queries `key-info`, as the supervisor gives a record to a page). */
const key = (over: Record<string, unknown>) => ({ key: PEM, checker: Uint8Array.from([0x98, 0xa7, 0x9e, 0x4e, 0xef, 0x21, 0x5b, 0x72]), checkerAccount: "verify-k1", seq: 3n, ...over });
/** The account's record as the plugin hands it (`account-status`): its sign-in key's code is held by a checker account, its owner key's by none. */
const status = (over: Record<string, unknown> = {}) => ({
    account: ME,
    owner: key({ checker: Uint8Array.from([1, 2, 3, 4, 5, 6, 7, 8]), checkerAccount: undefined, seq: 1n }),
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
/** The rows of a card's Details, opened: what each is called and what it says. */
const details = async (card: string) => {
    page().querySelector<HTMLButtonElement>(`[data-card="${card}"] .disc button.sum`)!.click();
    await settle();
    return [...page().querySelectorAll(`[data-card="${card}"] .disc .inner tr`)].map((row) => [...row.children].map((cell) => cell.textContent));
};

beforeAll(async () => {
    // (The page asks nothing by the clock in a test.)
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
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
    it("is not on the tab while every Details is closed: no label, no name, no id", () => {
        expect(page().querySelectorAll('[data-card="sign-in-key"], [data-card="owner-key"]')).toHaveLength(2);
        expect(page().querySelector("#tab")!.textContent).not.toMatch(/Checked by|verify-k1|0102/);
    });

    it("behind Details is \"Checked by\": the account that holds the code now, by the name it was handed for showing", async () => {
        expect(await details("sign-in-key")).toEqual([["Key", "ends EfGhIjKl"], ["Checked by", "verify-k1"], ["Sequence", "3"]]);
    });

    it("where no checker account holds the code any more, says so, with the id in fours", async () => {
        expect(await details("owner-key")).toEqual([["Key", "ends EfGhIjKl"], ["Checked by", "code that no checker account holds any more · 0102 0304 0506 0708"], ["Sequence", "1"]]);
    });

    it("a key that comes without an id of 8 bytes is not shown: the record is not read", async () => {
        for (const checker of [undefined, new Uint8Array(7), new Uint8Array(9)]) {
            answered = status({ active: key({ checker }) });
            await expect(security.record(ME), String(checker?.length)).rejects.toThrow("a key's checker is 8 bytes");
        }
        answered = status();
    });
});
