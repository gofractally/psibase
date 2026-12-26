// A KEY AMONG A SHARED ACCOUNT'S PEOPLE, drawn in happy-dom: the account page's own module
// (packages/system/AuthSig/ui/site/main.js) as it is, over ../../site/hooks.js as it is.
//
// A KEY'S CHECKER IS 8 BYTES, NEVER A NAME (gofractally/psibase#3275): the id of the code that checks the key's
// signatures, as the record holds it. The client plugin answers it as hex text (`checker`) and, beside it and for
// showing only, the name of the account that holds that code now (`checker_account`). Held here:
// - A KEY THAT STAYS IS HANDED BACK WITH THE 8 BYTES IT WAS READ WITH: the record as it would be (`setRecord`) reaches
//   the service's plugin with the key's `checker` and `key` as bytes, and with no name anywhere in it;
// - A NEW KEY GOES IN WITHOUT A CHECKER: the plugin takes a key handed in with none for a new one and gives it the
//   id of the code the chain holds now. No page works an id out, and none is put in its place here;
// - the name is not carried into the page at all, and the People tab says nothing of what checks a key.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { world } from "./world";

const { hooks } = (await import("../../site/hooks.js" as string)) as { hooks: Record<string, (...args: any[]) => any> };

const ME = "erin";
const ACCOUNT = "acme-treasury";
/** The key's checker and the key, as the client plugin writes bytes to a page: hex text. */
const CHECKER = "98a79e4eef215b72";
const KEY = "3059301306072a8648ce3d0201";
/** A key that is not in the record yet. */
const NEW_KEY = "3059301306072a8648ce3d0202";
const bytes = (hex: string) => Uint8Array.from((hex.match(/../g) ?? []).map((b) => parseInt(b, 16)));
const settle = async () => {
    for (let i = 0; i < 8; i++) await new Promise((done) => setTimeout(done, 0));
};
const page = () => document.getElementById("page")!;
const press = async (what: string) => {
    page().querySelector<HTMLButtonElement>(what)!.click();
    await settle();
};

/** The account's record as the client plugin gives it (`record`): three people and a key. */
const RECORD = {
    account: ACCOUNT,
    status: "ok",
    members: [
        { account: "alice", checker: "", checker_account: "", key: "", level: "approve", label: "" },
        { account: ME, checker: "", checker_account: "", key: "", level: "approve", label: "" },
        { account: "carol", checker: "", checker_account: "", key: "", level: "view", label: "" },
        { account: "", checker: CHECKER, checker_account: "verify-k1", key: KEY, level: "approve", label: "laptop key" },
    ],
    members_hidden: false,
    invited: [],
    defined_by: "",
    approvals_needed: "2",
    approvers: "3",
    public: false,
    control_needed: "2",
    lifetime: "604800",
    changes: "1",
    changed: "2026-12-14T02:15:00",
    your_level: "approve",
};
/** The proposal the change becomes, as the client plugin lists it once the plugin's call went through. */
const PROPOSED = { id: "9", account: ACCOUNT, on_behalf_of: [], points_at: "0", proposer: ME, reason: "", proposed: "2026-12-14T02:15:00", expires: "2026-12-21T02:15:00", expired: false, control: false, approved: [], rejected: [], can_still_approve: [], approvals_needed: "2", approvals: "0", complete: false, steps: [], sent_as: ACCOUNT, actions: [] };
let calls: any[] = [];
const serve = () => {
    calls = [];
    world.preLoadPlugins = async () => {};
    world.read = async (method, args) => {
        if (method === "names") return args.accounts as string[];
        if (method === "record") return args.account === ACCOUNT ? structuredClone(RECORD) : null;
        if (method === "waiting_count") return 0;
        if (method === "may_act") return "approve";
        if (method === "proposal") return null;
        if (method === "proposed_by") return calls.length ? [structuredClone(PROPOSED)] : [];
        return [];
    };
    world.functionCall = async (call) => void calls.push(call);
};
/** A member as it is handed on, without the members that are not there. */
const said = (member: Record<string, unknown>) => Object.fromEntries(Object.entries(member).filter(([, value]) => value !== undefined));

beforeAll(async () => {
    // (The page asks nothing by the clock in a test.)
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    document.body.innerHTML = `<div class="frame"><div class="acct-page tabbed" id="page"></div></div>`;
    world.hooks = hooks;
    await import("../../../../AuthSig/ui/site/main.js" as string);
    await settle();
});
beforeEach(async () => {
    serve();
    world.hooks = hooks;
    world.change(null);
    await settle();
    location.hash = `#/${ACCOUNT}/people`;
    world.change(ME);
    await settle();
});

describe("a key among the people of a shared account", () => {
    it("is read with its checker as the 8 bytes of an id, and the name beside it is not carried into the page", async () => {
        expect((await hooks.record(ACCOUNT)).members).toStrictEqual([
            { account: "alice", checker: undefined, key: undefined, level: "approve", label: "" },
            { account: ME, checker: undefined, key: undefined, level: "approve", label: "" },
            { account: "carol", checker: undefined, key: undefined, level: "view", label: "" },
            { account: undefined, checker: bytes(CHECKER), key: bytes(KEY), level: "approve", label: "laptop key" },
        ]);
    });

    it("is shown as a key, and the People tab says nothing of what checks it", () => {
        expect([...page().querySelectorAll<HTMLElement>('.prow[data-member="laptop key"] .nm small')].map((small) => small.textContent)).toEqual(["A key, not a person · always Approve"]);
        expect(page().textContent).not.toMatch(/verify-k1|98a7|Checked by/);
    });

    it("stays when the record is changed: the plugin is handed the 8 bytes and the key that were read, as bytes, and no name", async () => {
        await press('[role="switch"][aria-label="Public"]');
        await press('[data-do="save"]');
        await press('[data-do="save"]');
        expect(calls.map((call) => [call.service, call.plugin, call.intf, call.method])).toEqual([["auth-multi", "plugin", "api", "proposeSetRecord"]]);
        const [account, members, ...rules] = calls[0].params;
        expect([account, rules]).toEqual([ACCOUNT, [2, 2, true, 604800, ""]]);
        expect(members.map(said)).toStrictEqual([
            { account: "alice", level: "approve", label: "" },
            { account: ME, level: "approve", label: "" },
            { account: "carol", level: "view", label: "" },
            { checker: bytes(CHECKER), key: bytes(KEY), level: "approve", label: "laptop key" },
        ]);
    });

    // (No page hands in a new key yet: the People tab adds accounts only. What the hook does with one is held at the hook.)
    it("A NEW KEY GOES IN WITHOUT A CHECKER: the plugin is handed the key alone, beside the key that stays with its 8 bytes", async () => {
        const stays = { key: { checker: bytes(CHECKER), rawData: bytes(KEY) }, level: "approve", label: "laptop key" };
        const added = { key: { rawData: bytes(NEW_KEY) }, level: "approve", label: "phone key" };
        await hooks.proposeSetRecord(ACCOUNT, { members: [{ account: ME, level: "approve", label: "" }, stays, added], needed: 2, control: 2, public: false, lifetime: 604800 }, "");
        expect(calls[0].params[1].map(said)).toStrictEqual([
            { account: ME, level: "approve", label: "" },
            { checker: bytes(CHECKER), key: bytes(KEY), level: "approve", label: "laptop key" },
            { key: bytes(NEW_KEY), level: "approve", label: "phone key" },
        ]);
    });
});
