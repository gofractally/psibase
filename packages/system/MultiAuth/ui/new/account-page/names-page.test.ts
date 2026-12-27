// THE SHARED ACCOUNT'S PAGE OVER ITS REAL HOOKS MODULE, for a person and an account whose names do not fit their
// numbers (long names, gofractally/psibase#2608, #2718 item 8). Drawn in happy-dom: the account page's own module
// (packages/system/AuthSig/ui/site/main.js) as it is, over ../src/account-hooks.js as it is; what is played is the
// client plugin's reads and the service's plugin (`describe`, the commands), EACH AS IT ANSWERS IN THE BROWSER:
//   - a read says every account BY ITS NAME: the host writes an account of a compiled answer by its name before
//     the client plugin has it (packages/user/Supervisor/ui/src/host/pql.ts, `compiled`), and the plugin hands the
//     texts on;
//   - a live answer of what waits says every account BY ITS NAME too: the bytes the plugin wrote for this very person
//     and account in its own tests (../src/fixtures/waiting.names.*, kept by
//     ../../../client-plugin/tests/page_queries.rs). A command is done when such an answer shows what it did, so the
//     person must be found in it by the name the page has for them;
//   - `describe` works an action's packed arguments out itself and says an account as the text of its number,
//     which is no name where the name does not fit the number (`#` and 13 characters); the client plugin's `names`
//     gives the names.
// Held here, for such a person on the page of such an account:
//   - what waits for them is listed as waiting for them, and says by name whom it would add;
//   - the proposal's own page offers them Approve and Reject, and says by name whom it would add;
//   - their approval is said as soon as the service has it;
//   - their last approval is followed by the account's own send, asked of the plugin with the account's NAME; and
//     where the account is out of fuel the offer says the account and the person by name, and "Pay from" is the
//     person's own send;
//   - the People tab knows which row is theirs;
//   - the address the host is given for an action of the account opens the account's page.
/* eslint-disable @typescript-eslint/no-explicit-any */
import fs from "node:fs";
import path from "node:path";
import { beforeAll, beforeEach, describe, expect, it } from "vitest";

import { world } from "./world";

const { hooks } = (await import("../src/account-hooks.js" as string)) as { hooks: Record<string, (...args: any[]) => any> };

/** The person signed in (their name does not fit their number: its text is `#nocuqinptieqa`), as the host names them. */
const ME = "tkpklnzl";
/** The account of the address, by its name; and as the text of its number. */
const [ACCOUNT, TEAM] = ["our-team-of-2026-treasur", "#kqeh35ftkuwaa"];
/** Somebody the proposal would add, the same two ways. */
const [ADDED, NEW] = ["tkbznonku", "#lahl5g6q6hxia"];
const NAMES: Record<string, string> = { [TEAM]: ACCOUNT, [NEW]: ADDED };

const settle = async () => {
    for (let i = 0; i < 8; i++) await new Promise((done) => setTimeout(done, 0));
};
const page = () => document.getElementById("page")!;
const q = (selector: string) => page().querySelector<HTMLElement>(selector);
const texts = (selector: string) => [...page().querySelectorAll<HTMLElement>(selector)].map((one) => one.textContent);

/** The record and the one open proposal, as the client plugin gives them to a page: every account by its name. */
const RECORD = {
    account: ACCOUNT,
    status: "ok",
    members: [
        { account: "alice", checker: "", checker_account: "", key: "", level: "approve", label: "" },
        { account: ME, checker: "", checker_account: "", key: "", level: "approve", label: "" },
        { account: "carol", checker: "", checker_account: "", key: "", level: "approve", label: "" },
    ],
    members_hidden: false,
    invited: [],
    defined_by: "",
    approvals_needed: "3",
    approvers: "3",
    public: false,
    control_needed: "3",
    lifetime: "604800",
    changes: "1",
    changed: "2026-12-14T02:15:00",
    your_level: "approve",
};
const held = (over: Record<string, unknown> = {}) => ({
    id: "31",
    account: ACCOUNT,
    on_behalf_of: [],
    points_at: "0",
    proposer: "alice",
    reason: "",
    proposed: "2026-12-14T02:15:00",
    expires: "2099-12-21T02:15:00",
    expired: false,
    control: true,
    approved: [{ member: "alice", when: "2026-12-14T02:15:00" }],
    rejected: [],
    can_still_approve: [ME, "carol"],
    approvals_needed: "3",
    approvals: "1",
    complete: false,
    steps: [{ account: ACCOUNT, have: "1", needed: "3", proposal: "0" }],
    sent_as: ACCOUNT,
    actions: [{ sender: ACCOUNT, service: "auth-multi", method: "inviteMembers", data: "010203" }],
    ...over,
});
/** What the service's plugin says the action would do (`describe`): every account as the text of its number. */
const DESCRIBED = {
    known: true,
    title: `Invite ${NEW} to ${TEAM}`,
    sections: [{ title: "Invited", lines: [{ name: NEW, value: "Approve", now: undefined, change: "added", label: "", labelNow: undefined }] }],
    cautions: [],
    quoted: undefined,
    says: undefined,
    compared: true,
};

/** What the service has now, and what was sent to it. */
let now: Record<string, unknown> | null = held();
let sent: { method: string; params: unknown[] }[] = [];
/**
 * WHAT WAITS NOW, AS THE CLIENT PLUGIN ANSWERS THE PAGE'S LIVE QUERY: the name of the answer it wrote for that state
 * (`waiting.names.*`). A query is answered when it is opened, and every open one again when the service took a
 * command (`took`).
 */
let waits = "waiting.names.answer";
let open = new Set<(item: any) => void>();
const answered = () => ({ block: 43, pending: false, followed: true, answer: new Uint8Array(fs.readFileSync(path.resolve(__dirname, "../src/fixtures", `${waits}.bin`))) });
const took = (name: string) => {
    waits = name;
    for (const onItem of [...open]) onItem(answered());
};
const serve = () => {
    world.preLoadPlugins = async () => {};
    world.plugin = {
        live: (_query, onItem) => {
            open.add(onItem);
            queueMicrotask(() => open.has(onItem) && onItem(answered()));
            return () => void open.delete(onItem);
        },
        onState: (handler) => (handler({ status: "live", user: ME, reason: "" }), () => {}),
        onSession: () => () => {},
    };
    world.read = async (method, args) => {
        if (method === "names") return (args.accounts as string[]).map((account) => NAMES[account] ?? account);
        // (The service has a record of the account of the address, and of no other account.)
        if (method === "record") return args.account === ACCOUNT ? structuredClone(RECORD) : null;
        if (method === "proposal") return now && structuredClone(now);
        if (method === "awaiting" || method === "proposals_of") return now ? [structuredClone(now)] : [];
        if (method === "waiting_count") return 1;
        if (method === "may_act") return "approve";
        return [];
    };
    world.functionCall = async (call) => {
        if (call.method === "describe") return structuredClone(DESCRIBED);
        sent.push({ method: call.method, params: call.params });
        // (The service takes the person's approval.)
        if (call.method === "approve") {
            now = held({ approved: [...(held().approved as any[]), { member: ME, when: "2026-12-14T04:15:00" }], can_still_approve: ["carol"], approvals: "2" });
            took("waiting.names.own-approved-short.answer");
        }
        return undefined;
    };
};
/** Shows the page of the account, as the person, at `tab`, over the real hooks module. */
const show = async (tab: string) => {
    world.hooks = hooks;
    world.change(null);
    await settle();
    location.hash = `#/${ACCOUNT}/${tab}`;
    world.change(ME);
    await settle();
};

beforeAll(async () => {
    document.body.innerHTML = `<div class="frame"><div class="acct-page tabbed" id="page"></div></div>`;
    world.hooks = hooks;
    await import("../../../../AuthSig/ui/site/main.js" as string);
    await settle();
});
beforeEach(() => {
    now = held();
    sent = [];
    waits = "waiting.names.answer";
    open = new Set();
    serve();
});

describe("the page of an account, for a person, whose names do not fit their numbers", () => {
    it("lists what waits for the person as waiting for them, and says by name whom it would add", async () => {
        await show("waiting");
        expect(texts("h2[data-section]")).toEqual(["Waiting for you"]);
        const card = q(`[data-proposal="31"]`)!;
        expect(card.querySelector(".title")!.textContent).toBe(`Invite ${ADDED} to ${ACCOUNT}`);
        expect(card.querySelector(".sub2")!.textContent).toContain(`${ACCOUNT} · proposed by alice`);
        expect(card.querySelector(".meter small")!.textContent).toContain("you or carol can approve");
        expect(page().textContent).not.toContain("#");
    });

    it("offers them Approve and Reject on the proposal's own page, which says by name whom it would add", async () => {
        await show("waiting/31");
        expect(texts(`[data-do="reject"], [data-do="approve"]`)).toEqual(["Reject", "Approve"]);
        expect(texts(`[data-told] .big-title`)).toEqual([`Invite ${ADDED} to ${ACCOUNT}`]);
        expect(texts(`[data-section="Invited"] .k b`)).toEqual([ADDED]);
        expect(page().textContent).not.toContain("#");
    });

    it("says their approval as soon as the service has it", async () => {
        await show("waiting/31");
        q(`[data-do="approve"]`)!.click();
        await settle();
        expect(sent).toEqual([{ method: "approve", params: [31n] }]);
        expect(q("#said")?.textContent).toContain("Approved. 2 of 3 have approved.");
    });

    it("takes their last approval, then asks for the account's send by the account's name; where the account is out of fuel the offer says both by name, and \"Pay from\" is the person's own send", async () => {
        const last = { approved: [...(held().approved as any[]), { member: "carol", when: "2026-12-14T03:15:00" }], can_still_approve: [ME], approvals: "2" };
        now = held(last);
        waits = "waiting.names.last.answer";
        // (The service's own plugin's error for an account that cannot pay: its mark, as a failed call carries it.)
        const broke = Object.assign(new Error(`out-of-fuel: ${ACCOUNT} is out of fuel`), { name: "PluginError", pluginId: { service: "auth-multi", plugin: "plugin" } });
        world.functionCall = async (call) => {
            if (call.method === "describe") return structuredClone(DESCRIBED);
            sent.push({ method: call.method, params: call.params });
            if (call.method === "approve") {
                now = held({ approved: [...last.approved, { member: ME, when: "2026-12-14T04:15:00" }], can_still_approve: [], approvals: "3", complete: true });
                took("waiting.names.own-approved.answer");
            }
            if (call.method === "sendPreApproved") throw broke;
            if (call.method === "payAndSend") {
                now = null;
                took("waiting.names.gone.answer");
            }
            return undefined;
        };
        await show("waiting/31");
        expect(texts(`[data-do="approve"]`)).toEqual(["Approve and send"]);
        q(`[data-do="approve"]`)!.click();
        await settle();
        expect(sent).toEqual([
            { method: "approve", params: [31n] },
            { method: "sendPreApproved", params: [ACCOUNT, 31n] },
        ]);
        expect(texts("#offer .sheet h3, #offer .sheet p")).toEqual([`@${ACCOUNT} is out of fuel`, "Approved. 3 of 3 have approved. Not sent.", `Pay for sending it from @${ME}, including the space it uses?`]);
        expect(texts("#offer .sheet button")).toEqual(["Not now", `Pay from ${ME}`]);
        expect(page().textContent).not.toContain("#");
        q(`#offer [data-do="pay"]`)!.click();
        await settle();
        expect(sent.slice(2)).toEqual([{ method: "payAndSend", params: [31n] }]);
        expect(q("#said")?.textContent).toBe(`Sent. Paid from @${ME}.`);
    });

    it("knows which of the people is the person", async () => {
        await show("people");
        expect(texts(".prow[data-member] .nm b")).toEqual(["alice", ME, "carol"]);
        expect(texts(".prow .you").length).toBe(1);
        expect(q(`.prow[data-member="${ME}"] .you`)?.textContent).toBe("you");
    });
});

// THE ADDRESS THE PLUGIN WRITES. For an action of a shared account the host is told where the account's page shows
// it (auth-multi's client plugin, `render`; the plugin is held to this text in client-plugin/tests/long_names.rs).
// The page's address takes an account's NAME and nothing else, so the plugin writes the name, and where it has no
// name it gives no address: written with the text of the account's number, the address opens no account (the
// person's own account is no shared account, so the page asks which).
describe("the address the host is given for an action of an account whose name does not fit its number", () => {
    /** Opens the page at a path of the service's site, as the person. */
    const open = async (path: string) => {
        world.hooks = hooks;
        world.change(null);
        await settle();
        location.hash = new URL(path, "https://auth-multi.example").hash;
        world.change(ME);
        await settle();
    };
    it("opens that account's page at what waits, written with the account's name", async () => {
        await open(`/#/${ACCOUNT}/waiting`);
        expect(q("h1[data-account]")?.dataset.account).toBe(ACCOUNT);
        expect(q("#tab")?.dataset.tab).toBe("waiting");
        expect(q(`[data-proposal="31"] .title`)?.textContent).toBe(`Invite ${ADDED} to ${ACCOUNT}`);
    });

    it("opens no account, written with the text of the account's number", async () => {
        await open(`/#/${TEAM}/waiting`);
        expect(q(`[data-card="no-account"] h3`)?.textContent).toBe("Which account?");
        expect(q("h1[data-account]")).toBeNull();
    });
});
