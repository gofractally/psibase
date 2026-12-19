// THE SHARED ACCOUNT'S PAGE OVER ITS REAL HOOKS MODULE, for a person and an account whose names do not fit their
// numbers (long names, gofractally/psibase#2608, #2718 item 8). Drawn in happy-dom: the account page's own module
// (packages/system/AuthSig/ui/site/main.js) as it is, over ../../site/hooks.js as it is; what is played is the
// client plugin (its reads, as that plugin answers them) and the service's plugin (`describe`, the commands).
//
// The page holds NAMES: who is signed in, as the host names them, and the account of its address. The service says
// an account as the text of its number, which is no name where the name does not fit the number (`#` and 13
// characters). The page tells whose a thing is by holding the two against one another, so the hooks module hands
// it every account by its NAME. Held here, for such a person on the page of such an account:
//   - what waits for them is listed as waiting for them, and says its people by name;
//   - the proposal's own page offers them Approve and Reject, and says by name whom it would add;
//   - their approval is said as soon as the service has it, also the last one, which goes with the send;
//   - the People tab knows which row is theirs.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { world } from "./world";

const { hooks } = (await import("../../site/hooks.js" as string)) as { hooks: Record<string, (...args: any[]) => any> };

/** The person signed in and the account of the address, as the host names them; and as the service says them. */
const [ME, PERSON] = ["tkpklnzl", "#nocuqinptieqa"];
const [ACCOUNT, TEAM] = ["our-team-of-2026-treasur", "#kqeh35ftkuwaa"];
/** Somebody the proposal would add. */
const [ADDED, NEW] = ["tkbznonku", "#lahl5g6q6hxia"];
const NAMES: Record<string, string> = { [PERSON]: ME, [TEAM]: ACCOUNT, [NEW]: ADDED };

const settle = async () => {
    for (let i = 0; i < 8; i++) await new Promise((done) => setTimeout(done, 0));
};
const page = () => document.getElementById("page")!;
const q = (selector: string) => page().querySelector<HTMLElement>(selector);
const texts = (selector: string) => [...page().querySelectorAll<HTMLElement>(selector)].map((one) => one.textContent);

/** The record and the one open proposal, as the client plugin gives them to a page: every account as the service says it. */
const RECORD = {
    account: TEAM,
    status: "ok",
    members: [
        { account: "alice", key_service: "", key: "", level: "approve", label: "" },
        { account: PERSON, key_service: "", key: "", level: "approve", label: "" },
        { account: "carol", key_service: "", key: "", level: "approve", label: "" },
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
    id: "7",
    account: TEAM,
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
    can_still_approve: [PERSON, "carol"],
    approvals_needed: "3",
    approvals: "1",
    complete: false,
    steps: [{ account: TEAM, have: "1", needed: "3", proposal: "0" }],
    sent_as: TEAM,
    actions: [{ sender: TEAM, service: "auth-multi", method: "inviteMembers", data: "010203" }],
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
const serve = () => {
    world.preLoadPlugins = async () => {};
    world.read = async (method, args) => {
        if (method === "names") return (args.accounts as string[]).map((account) => NAMES[account] ?? account);
        if (method === "record") return structuredClone(RECORD);
        if (method === "proposal") return now && structuredClone(now);
        if (method === "awaiting" || method === "proposals_of") return now ? [structuredClone(now)] : [];
        if (method === "waiting_count") return 1;
        if (method === "may_act") return "approve";
        return [];
    };
    world.functionCall = async (call) => {
        if (call.method === "describe") return structuredClone(DESCRIBED);
        sent.push({ method: call.method, params: call.params });
        // (The service takes the person's approval: it says them as it says everybody.)
        if (call.method === "approve") now = held({ approved: [...(held().approved as any[]), { member: PERSON, when: "2026-12-14T04:15:00" }], can_still_approve: ["carol"], approvals: "2" });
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
    // (The page asks nothing by the clock in a test.)
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    document.body.innerHTML = `<div class="frame"><div class="acct-page tabbed" id="page"></div></div>`;
    world.hooks = hooks;
    await import("../../../../AuthSig/ui/site/main.js" as string);
    await settle();
});
beforeEach(() => {
    now = held();
    sent = [];
    serve();
});

describe("the page of an account, for a person, whose names do not fit their numbers", () => {
    it("lists what waits for the person as waiting for them, and says its people by name", async () => {
        await show("waiting");
        expect(texts("h2[data-section]")).toEqual(["Waiting for you"]);
        const card = q(`[data-proposal="7"]`)!;
        expect(card.querySelector(".title")!.textContent).toBe(`Invite ${ADDED} to ${ACCOUNT}`);
        expect(card.querySelector(".sub2")!.textContent).toContain(`${ACCOUNT} · proposed by alice`);
        expect(card.querySelector(".meter small")!.textContent).toContain("you or carol can approve");
        expect(page().textContent).not.toContain("#");
    });

    it("offers them Approve and Reject on the proposal's own page, which says by name whom it would add", async () => {
        await show("waiting/7");
        expect(texts(`[data-do="reject"], [data-do="approve"]`)).toEqual(["Reject", "Approve"]);
        expect(texts(`[data-told] .big-title`)).toEqual([`Invite ${ADDED} to ${ACCOUNT}`]);
        expect(texts(`[data-section="Invited"] .k b`)).toEqual([ADDED]);
        expect(page().textContent).not.toContain("#");
    });

    it("says their approval as soon as the service has it", async () => {
        await show("waiting/7");
        q(`[data-do="approve"]`)!.click();
        await settle();
        expect(sent).toEqual([{ method: "approve", params: [7n] }]);
        expect(q("#said")?.textContent).toContain("Approved. 2 of 3 have approved.");
    });

    it("knows which of the people is the person", async () => {
        await show("people");
        expect(texts(".prow[data-member] .nm b")).toEqual(["alice", ME, "carol"]);
        expect(texts(".prow .you").length).toBe(1);
        expect(q(`.prow[data-member="${ME}"] .you`)?.textContent).toBe("you");
    });

    // (claude/multiauth-press-pays, #2711: the approval that completes a proposal goes WITH ITS SEND, one transaction
    // of the person's; refused at the send, the approval goes alone.)
    it("takes their last approval with the send, and says the approval at once where the send was refused", async () => {
        const last = { approved: [...(held().approved as any[]), { member: "carol", when: "2026-12-14T03:15:00" }], can_still_approve: [PERSON], approvals: "2" };
        now = held(last);
        const closed = Object.assign(new Error("the account is closed to sends"), { refusal: { cause: "service", trxId: new Uint8Array(32), actionIndex: 1, service: "auth-multi", method: "sendpreapproved", bytes: new Uint8Array(), text: "the account is closed to sends" } });
        world.functionCall = async (call) => {
            if (call.method === "describe") return structuredClone(DESCRIBED);
            sent.push({ method: call.method, params: call.params });
            if (call.method === "approveAndSend") throw closed;
            if (call.method === "approve") now = held({ approved: [...last.approved, { member: PERSON, when: "2026-12-14T04:15:00" }], can_still_approve: [], approvals: "3", complete: true });
            return undefined;
        };
        await show("waiting/7");
        expect(texts(`[data-do="approve"]`)).toEqual(["Approve and send"]);
        q(`[data-do="approve"]`)!.click();
        await settle();
        expect(sent.map((call) => call.method)).toEqual(["approveAndSend", "approve"]);
        expect(q("#said")?.textContent).toContain("Approved. 3 of 3 have approved. Not sent: the account is closed to sends.");
    });
});
