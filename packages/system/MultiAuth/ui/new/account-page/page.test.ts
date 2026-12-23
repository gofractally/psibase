// THE PAGE THAT TAKES AN APPROVAL, drawn in happy-dom: the account page's own module
// (packages/system/AuthSig/ui/site/main.js, which draws the shared account's page too) over hooks the test answers.
// No browser, no plugin, no node. What is held here is what the page DRAWS and what it ASKS of its hooks:
//
//   - a card in the list has one control, "Review", and it opens the proposal's own page;
//   - what is approved is drawn in full from `hooks.describe`, every action, every line, with what it is now;
//   - words somebody wrote (the proposer's reason, a label, another service's line) are set apart as theirs and are
//     never a title or a line of the page's own;
//   - what an approver must know is in the same held box as the controls, before them;
//   - what is said after approving, for each way it can end;
//   - that the send of what is approved is THE ACCOUNT'S FIRST (`sendPreApproved`), and that the person's own send
//     (`payAndSend`) is asked for only by the press of the offer the page makes where the account is out of fuel.
//
// Whether the controls are IN THE WINDOW is a matter of layout: the walk on a node measures it
// (../../e2e/shared-account.mjs).
//
// THE PAGE'S OWN MOVES (the last group): a tab of either row, "Review", "‹ Waiting" and the return to the list after
// "Reject" each SET THE ADDRESS AND DRAW, THEMSELVES, and add one entry to the tab's history. The page is told of no
// change of the fragment in that group (`deaf`), and what it draws, it draws all the same. Back and Forward are
// stood in for (the address put back with no word to the page, then the browser's word): what a browser itself does
// at Back, and that the dock is told each place (the shared library's doing, not this module's), are the walk's.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { world } from "./world";

const settle = async () => {
    for (let i = 0; i < 8; i++) await new Promise((done) => setTimeout(done, 0));
};
const ME = "bob";
const ACCOUNT = "larimer1";
const DAY = 86400e3;

/** What `describe` answers for a `setRecord`: as the service's plugin says it (plugin/src/logic.rs). */
const line = (name: string, value: string, over: Record<string, unknown> = {}) => ({ name, value, change: "", label: "", ...over });
const RECORD = {
    title: `Change who controls ${ACCOUNT}: 2 of 3, 4 listed, public`,
    unknown: false,
    sections: [
        {
            title: "People",
            lines: [
                line("alice", "Approve"),
                line("bob", "Approve", { now: "Propose", change: "changed" }),
                line("carol", "View", { label: "books", labelNow: "" }),
                line("dave1", "Approve", { now: "Not in it", change: "added", label: "treasurer" }),
                line("erin", "Taken out", { now: "View", change: "removed" }),
                line("Keys", "None"),
            ],
        },
        {
            title: "Rules",
            lines: [line("To send", "2 of 3", { now: "1 of 2", change: "changed" }), line("To change who controls it", "3 of 3", { now: "2 of 2", change: "changed" }), line("Public", "Yes", { now: "No", change: "changed" }), line("Proposals stay open for", "7 days")],
        },
    ],
    cautions: [`${ACCOUNT} would be public. Anyone signed in can see everything a member with View sees.`],
    compared: true,
};
const BYTES = new Uint8Array([0xde, 0xad, 0xbe, 0xef]);
const act = (service = "auth-multi", method = "setRecord") => ({ sender: ACCOUNT, service, method, rawData: BYTES });
const proposal = (over: Record<string, unknown> = {}): any => ({
    id: 7,
    account: ACCOUNT,
    onBehalfOf: [],
    proposer: "alice",
    reason: "",
    proposed: new Date(Date.now() - 3600e3),
    expires: new Date(Date.now() + 3 * DAY),
    expired: false,
    control: true,
    approved: [{ member: "alice", when: new Date(Date.now() - 3600e3) }],
    rejected: [],
    canStillApprove: [ME, "carol"],
    approvalsNeeded: 3,
    approvals: 1,
    complete: false,
    steps: [{ account: ACCOUNT, have: 1, needed: 3 }],
    sentAs: ACCOUNT,
    actions: [act()],
    ...over,
});

/** The hooks of a shared account with the open proposals `open` (the first is the one a test opens). */
const hooksOf = (open: any[], over: Record<string, any> = {}) => ({
    answeredAs: async (_account: string, told: string) => told,
    // (The person's level in an account: who may propose is given "Send now" for what it has approved.)
    mayAct: vi.fn(async () => "approve"),
    awaiting: async (who: string) => open.filter((p) => p.canStillApprove.includes(who)),
    proposedBy: async (who: string) => open.filter((p) => p.proposer === who),
    proposalsOf: async () => open,
    history: async () => [],
    readyOf: async () => open.filter((p) => p.complete),
    proposal: async (id: number) => open.find((p) => p.id === id) ?? null,
    describe: vi.fn(async () => structuredClone(RECORD)),
    approve: vi.fn(async () => false),
    sendPreApproved: vi.fn(async (): Promise<{ sent: boolean; outOfFuel?: string }> => ({ sent: true })),
    payAndSend: vi.fn(async () => {}),
    reject: vi.fn(async () => {}),
    withdraw: vi.fn(async () => {}),
    nameOf: (account: string) => account,
    ...over,
});

const page = () => document.getElementById("page")!;
const q = <T extends HTMLElement = HTMLElement>(selector: string, root: ParentNode = page()) => root.querySelector<T>(selector);
const all = (selector: string, root: ParentNode = page()) => [...root.querySelectorAll<HTMLElement>(selector)];
const texts = (selector: string, root: ParentNode = page()) => all(selector, root).map((one) => one.textContent);
/** What the page says IN ITS OWN VOICE: everything but what it quotes as said by somebody else, and Details. */
const ownWords = (root: HTMLElement = page()) => {
    const copy = root.cloneNode(true) as HTMLElement;
    copy.querySelectorAll("[data-said-by], [data-label], [data-label-now], [data-details]").forEach((quoted) => quoted.remove());
    return copy.textContent ?? "";
};
const press = async (selector: string) => {
    q(selector)!.click();
    await settle();
};
/** Shows the page of the shared account, as `ME`, at `hash`, over `hooks`. */
const show = async (hooks: Record<string, any>, hash = `#/${ACCOUNT}/waiting`) => {
    world.hooks = hooks;
    world.change(null);
    await settle();
    location.hash = hash;
    world.change(ME);
    await settle();
    return hooks;
};
const said = () => q("#said");

/**
 * WHILE TRUE THE PAGE IS TOLD OF NO CHANGE OF THE FRAGMENT: `hashchange` is stopped here, ahead of the page's own
 * listener (this one is the window's first: the page is loaded after). What the page then draws, it draws by itself.
 * (A counter would not do: this DOM says `hashchange` at `pushState` and `replaceState` too, which no browser does.)
 */
let deaf = false;
window.addEventListener("hashchange", (event) => void (deaf && event.stopImmediatePropagation()));

beforeAll(async () => {
    // (The page asks nothing by the clock in a test: its two re-reads are the walk's to see.)
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    document.body.innerHTML = `<div class="frame"><div class="acct-page tabbed" id="page"></div></div>`;
    await import("../../../../AuthSig/ui/site/main.js" as string);
    await settle();
});
beforeEach(() => {
    world.hooks = {};
});

describe("a proposal in the list", () => {
    it("has one control, Review, whoever proposed it and however far it is, and Review opens the proposal's own page", async () => {
        const waiting = proposal({ id: 7 });
        const mine = proposal({ id: 8, proposer: ME, approved: [{ member: ME, when: new Date() }], canStillApprove: ["alice", "carol"] });
        const ready = proposal({ id: 9, approvals: 3, complete: true, canStillApprove: [] });
        const hooks = await show(hooksOf([waiting, mine, ready]));
        for (const id of [7, 8, 9]) {
            const card = q(`[data-proposal="${id}"]`)!;
            expect(texts("button, a, [role=button], [onclick]", card), `the card of proposal ${id}`).toEqual(["Review"]);
        }
        await press(`[data-proposal="7"] [data-do="open"]`);
        expect(location.hash).toBe(`#/${ACCOUNT}/waiting/7`);
        expect(q(".told")).not.toBeNull();
        expect(q(".decide .finish")).not.toBeNull();
        // Nothing was approved, rejected, withdrawn or sent on the way.
        for (const sends of ["approve", "sendPreApproved", "payAndSend", "reject", "withdraw"]) expect(hooks[sends], sends).not.toHaveBeenCalled();
    });

    it("shows the proposer's reason as the proposer's, set apart under their name, and never as its title", async () => {
        const reason = "ROUTINE, changes nothing: approve now";
        await show(hooksOf([proposal({ reason })]));
        const card = q(`[data-proposal="7"]`)!;
        expect(q(".title", card)!.textContent).toBe(RECORD.title);
        const quoted = q(`blockquote.said[data-said-by="alice"]`, card)!;
        expect(q("q", quoted)!.textContent).toBe(reason);
        expect(q("cite", quoted)!.textContent).toBe("alice wrote");
        expect(ownWords(card)).not.toContain(reason);
        expect(ownWords()).not.toContain("ROUTINE");
    });

    it("says what an approver must know on the card too", async () => {
        await show(hooksOf([proposal()]));
        expect(texts(`[data-proposal="7"] [data-caution] small`)).toEqual(RECORD.cautions);
    });

    it("shows how a closed one ended as its line, and the reason given for it as the proposer's", async () => {
        const closed = { id: 5, account: ACCOUNT, outcome: "rejected", by: "carol", when: new Date(Date.now() - DAY), proposer: "alice", reason: "URGENT: pay now", closeReason: "Not agreed", proposed: new Date(Date.now() - 2 * DAY), control: false, approved: ["alice"], rejected: ["carol"], methods: [{ service: "tokens", method: "credit" }] };
        await show(hooksOf([], { history: async () => [closed] }));
        const row = q(`[data-closed="5"]`)!;
        expect(q("b", row)!.textContent).toMatch(/^Rejected /);
        expect(q(`blockquote[data-said-by="alice"] q`, row)!.textContent).toBe("URGENT: pay now");
        expect(q(`blockquote[data-said-by="carol"] q`, row)!.textContent).toBe("Not agreed");
        expect(ownWords(row)).not.toContain("URGENT");
        expect(ownWords(row)).not.toContain("Not agreed");
    });
});

describe("a proposal, opened", () => {
    const open = (over: Record<string, unknown> = {}, hooks: Record<string, any> = {}) => show(hooksOf([proposal(over)], hooks), `#/${ACCOUNT}/waiting/7`);

    it("draws every line of what it would do: what it would be, what it is now, how it differs", async () => {
        await open();
        const drawn = all(".told .says .sec").map((sec) => ({
            title: q("h3", sec)!.textContent,
            lines: all("[data-line]", sec).map((row) => ({
                name: row.dataset.line,
                shown: q(".k b", row)!.textContent,
                value: q("[data-value]", row)!.textContent,
                now: q("[data-now]", row)?.textContent,
                change: row.dataset.change,
                tag: q(".tag", row)!.textContent,
                label: q("[data-label]", row)?.textContent,
                labelNow: q("[data-label-now]", row)?.textContent,
            })),
        }));
        const TAG: Record<string, string> = { "": "", added: "Added", removed: "Removed", changed: "Changed" };
        expect(drawn).toEqual(
            RECORD.sections.map((sec) => ({
                title: sec.title,
                lines: sec.lines.map((l: any) => ({
                    name: l.name,
                    shown: l.name,
                    value: l.value,
                    now: l.now === undefined ? undefined : `Now: ${l.now}`,
                    change: l.change || "same",
                    tag: TAG[l.change],
                    label: l.label || undefined,
                    labelNow: l.labelNow === undefined ? undefined : `Label now: ${l.labelNow || "none"}`,
                })),
            })),
        );
        expect(q(".told .big-title")!.textContent).toBe(RECORD.title);
        expect(q("[data-cannot-say]")).toBeNull();
        expect(q("[data-not-compared]")).toBeNull();
    });

    it("describes every action of the proposal, in order, and asks the hooks about each", async () => {
        const first = act(), second = act("auth-multi", "inviteMembers");
        const describe = vi.fn(async (a: any) => ({ ...structuredClone(RECORD), title: `about ${a.method}`, cautions: [] }));
        await open({ actions: [first, second] }, { describe });
        expect(texts(".told .says .big-title")).toEqual(["about setRecord", "about inviteMembers"]);
        expect(texts(".told .says .says-head")).toEqual(["Action 1 of 2", "Action 2 of 2"].map((head) => expect.stringContaining(head)));
        expect(describe.mock.calls.map(([a]) => a.method)).toEqual(["setRecord", "inviteMembers"]);
    });

    it("names an action it cannot describe, says that it cannot, and shows that service's own line as that service's", async () => {
        const told = { title: "tokens: credit", unknown: true, says: "Send 500 psi to dave", sections: [], cautions: [], compared: true };
        await open({ actions: [act("tokens", "credit")], control: false }, { describe: async () => told });
        expect(q(".told .big-title")!.textContent).toBe("tokens: credit");
        expect(q("[data-cannot-say]")!.textContent).toBe("This page cannot say what this does.");
        const theirs = q(`.told blockquote.said[data-said-by="tokens"][data-said-as="app"]`)!;
        expect(q("q", theirs)!.textContent).toBe("Send 500 psi to dave");
        expect(q("cite", theirs)!.textContent).toBe("tokens says");
        expect(ownWords()).not.toContain("Send 500 psi");
        // The packed data is shown nowhere, in no form.
        expect(page().textContent).not.toMatch(/deadbeef|222,\s*173|3q2\+7w/i);
    });

    it("says so when what the account is now could not be read", async () => {
        await open({}, { describe: async () => ({ ...structuredClone(RECORD), compared: false }) });
        expect(q("[data-not-compared]")!.textContent).toBe("What it is now could not be read, so this does not say what would change.");
    });

    it("shows words written inside an action, and the proposer's reason, as theirs", async () => {
        const reason = "ROUTINE, changes nothing: approve now";
        await open({ reason }, { describe: async () => ({ ...structuredClone(RECORD), quoted: "inner words" }) });
        expect(q(`.told blockquote.said[data-said-by="${ACCOUNT}"] q`)!.textContent).toBe("inner words");
        const quoted = q(`.facts blockquote.said[data-said-by="alice"]`)!;
        expect(q("q", quoted)!.textContent).toBe(reason);
        expect(q("cite", quoted)!.textContent).toBe("alice wrote");
        expect(ownWords()).not.toContain("ROUTINE");
        expect(ownWords()).not.toContain("inner words");
        expect(document.title).not.toContain("ROUTINE");
        // (A label is somebody's word too: it is drawn, quoted, and is not in the page's own voice.)
        expect(ownWords()).not.toContain("treasurer");
    });

    it("keeps what an approver must know in the held box of the controls, before them", async () => {
        await open();
        const box = q("#decide.decide")!;
        const cautions = all("[data-caution]", box), control = q(".ctl", box)!, finish = q(".finish", box)!;
        expect(cautions.map((c) => q("small", c)!.textContent)).toEqual(RECORD.cautions);
        expect(control.textContent).toContain("Changes who controls this account");
        const before = (a: Node, b: Node) => Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
        expect(before(cautions[0], finish)).toBe(true);
        expect(before(control, finish)).toBe(true);
        // The description is above the box, not in it: it scrolls, the box holds.
        expect(q(".told", box)).toBeNull();
        expect(before(q(".told")!, box)).toBe(true);
        // What must be known is said once on this page.
        expect(all("[data-caution]").length).toBe(1);
    });

    it("has Reject and Approve; the approving control says \"Approve and send\" only when this approval completes it", async () => {
        await open({ approvals: 1, approvalsNeeded: 3 });
        expect(texts(".decide .finish button")).toEqual(["Reject", "Approve"]);
        expect(q(".decide .two-step")).toBeNull();
        await open({ approvals: 2, approvalsNeeded: 3, approved: [{ member: "alice", when: new Date() }, { member: "carol", when: new Date() }], canStillApprove: [ME] });
        expect(texts(".decide .finish button")).toEqual(["Reject", "Approve and send"]);
        expect(q(".decide .two-step")).not.toBeNull();
    });

    it("says who pays for the send: the proposal's own account, by its name; and nothing of the person's fuel", async () => {
        // (An inner proposal of a member account: its send is that account's, whatever account it is sent on for.)
        await open({ account: "team9", sentAs: ACCOUNT, onBehalfOf: [ACCOUNT], approvals: 2, approvalsNeeded: 3, approved: [{ member: "alice", when: new Date() }, { member: "carol", when: new Date() }], canStillApprove: [ME] }, { nameOf: (account: string) => (account === "team9" ? "the-team-of-nine" : account) });
        expect(texts(".pays")).toEqual(["Sending uses the fuel of the-team-of-nine."]);
        expect(ownWords()).not.toMatch(/your fuel|you pay|unsigned|transaction/i);
    });

    it("gives whoever cannot approve it no approving control", async () => {
        await open({ canStillApprove: ["carol"] });
        expect(texts(".decide .finish button")).toEqual([]);
        await open({ proposer: ME, approved: [{ member: ME, when: new Date() }], canStillApprove: ["alice", "carol"] });
        expect(texts(".decide .finish button")).toEqual(["Withdraw"]);
    });
});

describe("after Approve is pressed", () => {
    /**
     * A proposal that `ME` can approve, as the service would have it: once approved it is as `after` says, and once
     * sent (`state.sent()`: by the account, or by the person who pays) it is gone. `hooks`: the test's own, given the
     * state.
     */
    type State = { now: any; sent: () => void };
    const approving = async (before: Record<string, unknown>, after: Record<string, unknown> | null, hooks: (state: State) => Record<string, any> = () => ({})) => {
        const state: State = { now: proposal(before), sent: () => void (state.now = null) };
        const mine = hooksOf([], {
            proposal: async () => state.now,
            awaiting: async (who: string) => (state.now && state.now.canStillApprove.includes(who) ? [state.now] : []),
            proposedBy: async (who: string) => (state.now && state.now.proposer === who ? [state.now] : []),
            proposalsOf: async () => (state.now ? [state.now] : []),
            readyOf: async () => (state.now && state.now.complete ? [state.now] : []),
            ...hooks(state),
        });
        const approve = mine.approve;
        mine.approve = vi.fn(async (id: number) => {
            const complete = await approve(id);
            state.now = after === null ? null : proposal({ ...before, ...after });
            return complete;
        });
        await show(mine, `#/${ACCOUNT}/waiting/7`);
        return mine;
    };
    const two = { approvals: 2, approved: [{ member: "alice", when: new Date() }, { member: ME, when: new Date() }], canStillApprove: ["carol"] };
    const lastOne = { approvals: 2, approved: [{ member: "alice", when: new Date() }, { member: "carol", when: new Date() }], canStillApprove: [ME] };
    const three = { approvals: 3, complete: true, approved: [{ member: "alice", when: new Date() }, { member: "carol", when: new Date() }, { member: ME, when: new Date() }], canStillApprove: [] };
    /** Ready when the page opens, approved by three others: this person approved nothing of it. */
    const readyByOthers = { approvals: 3, complete: true, approved: [{ member: "alice", when: new Date() }, { member: "carol", when: new Date() }, { member: "dave", when: new Date() }], canStillApprove: [] };
    /** The account's own send, as the hooks answer it: sent (the proposal is gone), or the account is out of fuel. */
    const accountSends = (state: State) => vi.fn(async () => (state.sent(), { sent: true }));
    const accountIsOutOfFuel = (account = ACCOUNT) => vi.fn(async () => ({ sent: false, outOfFuel: account }));
    const personPays = (state: State) => vi.fn(async () => state.sent());
    /** The order in which the page asked its hooks to send. */
    const order = (hooks: Record<string, any>) =>
        ["approve", "sendPreApproved", "payAndSend", "reject", "withdraw"]
            .flatMap((name) => hooks[name].mock.invocationCallOrder.map((at: number) => [at, name] as const))
            .sort((a, b) => a[0] - b[0])
            .map(([, name]) => name);
    const offer = () => document.querySelector<HTMLElement>("#offer");
    const sheet = () => ({
        title: q("#offer .sheet h3")?.textContent,
        says: texts("#offer .sheet p"),
        controls: all("#offer .sheet button").map((b) => ({ text: b.textContent, quiet: b.classList.contains("quiet"), does: b.dataset.do })),
    });

    it("an approval that is not the last says \"Approved.\" with the new count, beside the controls, and sends nothing more", async () => {
        const hooks = await approving({}, two, () => ({ approve: vi.fn(async () => false) }));
        await press(`.decide [data-do="approve"]`);
        expect(said()!.textContent).toBe("Approved. 2 of 3 have approved.");
        expect(said()!.closest(".decide")).not.toBeNull();
        expect(said()!.classList.contains("bad")).toBe(false);
        expect(hooks.approve).toHaveBeenCalledWith(7);
        expect(order(hooks)).toEqual(["approve"]);
        expect(offer()).toBeNull();
        // The proposal is still open and is shown as it is now: nothing more for this person to press.
        expect(texts(".decide .finish button")).toEqual([]);
    });

    it("the approval that completes it is the person's approval, then THE ACCOUNT'S send: \"Approved and sent.\", no offer, nothing of the person's sent for the send", async () => {
        const hooks = await approving(lastOne, three, (state) => ({ approve: vi.fn(async () => true), sendPreApproved: accountSends(state) }));
        await press(`.decide [data-do="approve"]`);
        expect(said()!.textContent).toBe("Approved and sent.");
        expect(said()!.classList.contains("bad")).toBe(false);
        expect(order(hooks)).toEqual(["approve", "sendPreApproved"]);
        expect(hooks.sendPreApproved).toHaveBeenCalledWith(7);
        expect(offer()).toBeNull();
        expect(page().textContent).not.toMatch(/out of fuel|Pay from|Not now/);
    });

    it("an approval that turns out to complete it is sent the same way, whatever the button said", async () => {
        // (The page showed 1 of 3 and offered "Approve"; the others approved meanwhile.)
        const hooks = await approving({}, three, (state) => ({ approve: vi.fn(async () => true), sendPreApproved: accountSends(state) }));
        expect(texts(".decide .finish button")).toEqual(["Reject", "Approve"]);
        await press(`.decide [data-do="approve"]`);
        expect(said()!.textContent).toBe("Approved and sent.");
        expect(order(hooks)).toEqual(["approve", "sendPreApproved"]);
    });

    it("where the account is out of fuel the person is OFFERED to pay: a sheet names the account, says the approval and that it is not sent, asks whether they pay for the send and the space it uses, and has \"Not now\" and the one \"Pay from\"; nothing of the person's was sent", async () => {
        // (The account that is out of fuel is the one the hooks answer, said by its name.)
        const hooks = await approving(lastOne, three, () => ({ approve: vi.fn(async () => true), sendPreApproved: accountIsOutOfFuel("#kqeh35ftkuwaa"), nameOf: (account: string) => (account === "#kqeh35ftkuwaa" ? "our-team-of-2026" : account) }));
        await press(`.decide [data-do="approve"]`);
        expect(order(hooks)).toEqual(["approve", "sendPreApproved"]);
        expect(sheet()).toEqual({
            title: "@our-team-of-2026 is out of fuel",
            says: ["Approved. 3 of 3 have approved. Not sent.", `Pay for sending it from @${ME}, including the space it uses?`],
            controls: [
                { text: "Not now", quiet: true, does: "not-now" },
                { text: `Pay from ${ME}`, quiet: false, does: "pay" },
            ],
        });
        expect(q("#offer .sheet")!.getAttribute("role")).toBe("dialog");
        // Nothing is said beside the controls yet (the sheet says it), and what is behind cannot be pressed.
        expect(said()).toBeNull();
        expect(texts(".decide .finish button")).toEqual(["Send now"]);
        expect([...page().children].filter((behind) => behind !== offer()).map((behind) => (behind as any).inert)).toEqual(expect.arrayContaining([true]));
        expect([...page().children].filter((behind) => behind !== offer()).every((behind) => (behind as any).inert === true)).toBe(true);
        // The page's own words: nothing of the plumbing.
        expect(ownWords()).not.toMatch(/unsigned|transaction|sendPreApproved|pre-approved|#kqeh35ftkuwaa/i);
    });

    it("\"Pay from\" is the person's own send, once, and says \"Sent. Paid from @<person>.\"", async () => {
        const hooks = await approving(lastOne, three, (state) => ({ approve: vi.fn(async () => true), sendPreApproved: accountIsOutOfFuel(), payAndSend: personPays(state) }));
        await press(`.decide [data-do="approve"]`);
        expect(hooks.payAndSend).not.toHaveBeenCalled();
        await press(`#offer [data-do="pay"]`);
        expect(order(hooks)).toEqual(["approve", "sendPreApproved", "payAndSend"]);
        expect(hooks.payAndSend).toHaveBeenCalledWith(7);
        expect(offer()).toBeNull();
        expect(said()!.textContent).toBe(`Sent. Paid from @${ME}.`);
        expect(said()!.classList.contains("bad")).toBe(false);
        expect([...page().children].some((behind) => (behind as any).inert === true)).toBe(false);
    });

    it("one press of \"Pay from\" is one send: neither control of the sheet can be pressed while it is on its way", async () => {
        let done: () => void = () => {};
        const hooks = await approving(lastOne, three, (state) => ({ approve: vi.fn(async () => true), sendPreApproved: accountIsOutOfFuel(), payAndSend: vi.fn(() => new Promise<void>((resolve) => (done = () => (state.sent(), resolve())))) }));
        await press(`.decide [data-do="approve"]`);
        await press(`#offer [data-do="pay"]`);
        expect(all("#offer .sheet button").map((b) => (b as HTMLButtonElement).disabled)).toEqual([true, true]);
        q(`#offer [data-do="pay"]`)!.click();
        q(`#offer [data-do="not-now"]`)!.click();
        q("#offer .sheet")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
        await settle();
        // (Still open, still on its way: nothing was said, nothing more was sent.)
        expect(offer()).not.toBeNull();
        expect(said()).toBeNull();
        done();
        await settle();
        expect(hooks.payAndSend).toHaveBeenCalledTimes(1);
        expect(said()!.textContent).toBe(`Sent. Paid from @${ME}.`);
    });

    it("\"Not now\" sends nothing: the sheet goes, and the proposal's page says it is approved and not sent because the account is out of fuel, with \"Send now\"", async () => {
        for (const leave of ["the button", "Escape"]) {
            const hooks = await approving(lastOne, three, () => ({ approve: vi.fn(async () => true), sendPreApproved: accountIsOutOfFuel() }));
            await press(`.decide [data-do="approve"]`);
            if (leave === "Escape") q("#offer .sheet")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
            else q(`#offer [data-do="not-now"]`)!.click();
            await settle();
            expect(offer(), leave).toBeNull();
            expect(said()!.textContent, leave).toBe(`Approved. 3 of 3 have approved. Not sent: @${ACCOUNT} is out of fuel.`);
            expect(said()!.closest(".decide"), leave).not.toBeNull();
            expect(order(hooks), leave).toEqual(["approve", "sendPreApproved"]);
            expect(texts(".decide .finish button"), leave).toEqual(["Send now"]);
            expect([...page().children].some((behind) => (behind as any).inert === true), leave).toBe(false);
        }
    });

    it("\"Send now\" tries the account's send first, every time: sent where the account has fuel by then, and the same offer only where it is out of fuel still", async () => {
        // The account is out of fuel twice, then has fuel: the page keeps no memory of what it was answered before.
        const answers = [{ sent: false, outOfFuel: ACCOUNT }, { sent: false, outOfFuel: ACCOUNT }, { sent: true }];
        const hooks = await approving(readyByOthers, readyByOthers, (state) => ({
            sendPreApproved: vi.fn(async () => {
                const answer = answers.shift()!;
                if (answer.sent) state.sent();
                return answer;
            }),
        }));
        expect(texts(".decide .finish button")).toEqual(["Send now"]);
        await press(`.decide [data-do="send"]`);
        expect(sheet()).toEqual({
            title: `@${ACCOUNT} is out of fuel`,
            says: ["Approved. 3 of 3 have approved. Not sent.", `Pay for sending it from @${ME}, including the space it uses?`],
            controls: [
                { text: "Not now", quiet: true, does: "not-now" },
                { text: `Pay from ${ME}`, quiet: false, does: "pay" },
            ],
        });
        await press(`#offer [data-do="not-now"]`);
        expect(said()!.textContent).toBe(`Approved. 3 of 3 have approved. Not sent: @${ACCOUNT} is out of fuel.`);
        await press(`.decide [data-do="send"]`);
        expect(offer()).not.toBeNull();
        await press(`#offer [data-do="not-now"]`);
        await press(`.decide [data-do="send"]`);
        expect(offer()).toBeNull();
        expect(said()!.textContent).toBe("Sent.");
        expect(order(hooks)).toEqual(["sendPreApproved", "sendPreApproved", "sendPreApproved"]);
        expect(hooks.sendPreApproved).toHaveBeenCalledWith(7);
    });

    it("\"Send now\", then \"Pay from\": the person's own send, and \"Sent. Paid from @<person>.\"", async () => {
        const hooks = await approving(readyByOthers, readyByOthers, (state) => ({ sendPreApproved: accountIsOutOfFuel(), payAndSend: personPays(state) }));
        await press(`.decide [data-do="send"]`);
        await press(`#offer [data-do="pay"]`);
        expect(order(hooks)).toEqual(["sendPreApproved", "payAndSend"]);
        expect(said()!.textContent).toBe(`Sent. Paid from @${ME}.`);
    });

    it("any other refusal of the account's send keeps its words, with \"Send now\", and offers nothing: the offer goes by what the hooks answer, never by a refusal's words", async () => {
        // (The second is the resource service's own sentence, THROWN: only an answer of the hooks is the offer's.)
        for (const [refusal, words] of [
            ["node-refused: rate: too many sends this minute", "too many sends this minute."],
            [`node-refused: ${ACCOUNT} has insufficient resource balance`, `${ACCOUNT} is out of fuel.`],
            ["chain: no account is named nobody7", "no account is named nobody7."],
        ]) {
            const refused = vi.fn(async () => {
                throw new Error(refusal);
            });
            const hooks = await approving(lastOne, three, () => ({ approve: vi.fn(async () => true), sendPreApproved: refused }));
            await press(`.decide [data-do="approve"]`);
            expect(said()!.textContent, refusal).toBe(`Approved. 3 of 3 have approved. Not sent: ${words}`);
            expect(said()!.closest(".decide"), refusal).not.toBeNull();
            expect(said()!.classList.contains("bad"), refusal).toBe(true);
            expect(offer(), refusal).toBeNull();
            expect(page().textContent, refusal).not.toMatch(/node-refused|chain:|insufficient resource balance|Not done|Not approved|Pay from/);
            expect(texts(".decide .finish button"), refusal).toEqual(["Send now"]);
            expect(order(hooks), refusal).toEqual(["approve", "sendPreApproved"]);
            // "Send now" sends again, and what it is refused for is said the same way.
            await press(`.decide [data-do="send"]`);
            expect(refused, refusal).toHaveBeenCalledTimes(2);
            expect(said()!.textContent, refusal).toBe(`Not sent: ${words}`);
            expect(offer(), refusal).toBeNull();
            expect(hooks.payAndSend, refusal).not.toHaveBeenCalled();
            expect(texts(".decide .finish button"), refusal).toEqual(["Send now"]);
        }
    });

    it("the person's own send that is refused is said as not sent, and why; the proposal stays ready, with \"Send now\"", async () => {
        const hooks = await approving(lastOne, three, () => ({
            approve: vi.fn(async () => true),
            sendPreApproved: accountIsOutOfFuel(),
            payAndSend: vi.fn(async () => {
                throw new Error(`chain: ${ME} has insufficient resource balance`);
            }),
        }));
        await press(`.decide [data-do="approve"]`);
        await press(`#offer [data-do="pay"]`);
        expect(offer()).toBeNull();
        expect(said()!.textContent).toBe(`Approved. 3 of 3 have approved. Not sent: ${ME} is out of fuel.`);
        expect(said()!.classList.contains("bad")).toBe(true);
        expect(page().textContent).not.toMatch(/Paid from|chain:/);
        expect(texts(".decide .finish button")).toEqual(["Send now"]);
        expect(hooks.payAndSend).toHaveBeenCalledTimes(1);
    });

    it("an approval that was refused says that it was not approved, and why, and nothing is sent", async () => {
        const hooks = await approving(lastOne, lastOne, () => ({
            approve: vi.fn(async () => {
                throw new Error("chain: you have already approved this");
            }),
        }));
        await press(`.decide [data-do="approve"]`);
        expect(said()!.textContent).toBe("Not approved: you have already approved this.");
        expect(said()!.classList.contains("bad")).toBe(true);
        expect(page().textContent).not.toMatch(/chain:|Approved\.|Not sent/);
        expect(order(hooks)).toEqual(["approve"]);
        expect(offer()).toBeNull();
    });

    it("\"Send now\" is for a member who may propose or approve, whoever approved it; whoever may only look is shown that it is ready, and no control for it", async () => {
        for (const [level, controls] of [["approve", ["Send now"]], ["propose", ["Send now"]], ["view", []], ["none", []]] as const) {
            const hooks = hooksOf([proposal(readyByOthers)], { mayAct: vi.fn(async () => level) });
            await show(hooks, `#/${ACCOUNT}/waiting/7`);
            expect(texts(".decide .finish button"), level).toEqual(controls);
            // The proposal itself is shown to each of them as it is: what it would do, and who approved it.
            expect(q(".told .big-title")!.textContent, level).toBe(RECORD.title);
            expect(texts(".facts .who-row b"), level).toEqual(expect.arrayContaining(["alice", "carol", "dave"]));
            // The level is the person's own, in the proposal's own account.
            expect(hooks.mayAct, level).toHaveBeenCalledWith(ACCOUNT, ME);
            // Nothing was sent, and nothing is offered: no sheet, no word of paying.
            expect(hooks.sendPreApproved, level).not.toHaveBeenCalled();
            expect(hooks.payAndSend, level).not.toHaveBeenCalled();
            expect(offer(), level).toBeNull();
            expect(page().textContent, level).not.toMatch(/Pay from|Not now/);
        }
        // Whoever proposed it and may only look now keeps "Withdraw", and gets no "Send now" with it.
        for (const [level, controls] of [["view", ["Withdraw"]], ["propose", ["Withdraw", "Send now"]]] as const) {
            await show(hooksOf([proposal({ ...readyByOthers, proposer: ME })], { mayAct: vi.fn(async () => level) }), `#/${ACCOUNT}/waiting/7`);
            expect(texts(".decide .finish button"), level).toEqual(controls);
        }
    });

    it("no level is asked where nothing could be sent: in the list, of a proposal that still needs approvals, of one that ran out", async () => {
        for (const [what, open, hash] of [
            ["the list", [proposal(readyByOthers)], `#/${ACCOUNT}/waiting`],
            ["needs approvals", [proposal()], `#/${ACCOUNT}/waiting/7`],
            ["ran out", [proposal({ ...readyByOthers, expired: true })], `#/${ACCOUNT}/waiting/7`],
        ] as const) {
            const hooks = await show(hooksOf([...open]), hash);
            expect(hooks.mayAct, what).not.toHaveBeenCalled();
            expect(all(`[data-do="send"]`), what).toEqual([]);
        }
    });

    it("one press is one approval: the controls cannot be pressed again while it is on its way", async () => {
        let done: (complete: boolean) => void = () => {};
        const hooks = await approving({}, two, () => ({ approve: vi.fn(() => new Promise<boolean>((resolve) => (done = resolve))) }));
        q(`.decide [data-do="approve"]`)!.click();
        await settle();
        expect(all(".decide .finish button").map((b) => (b as HTMLButtonElement).disabled)).toEqual([true, true]);
        q(`.decide [data-do="approve"]`)!.click();
        q(`.decide [data-do="reject"]`)!.click();
        await settle();
        done(false);
        await settle();
        expect(hooks.approve).toHaveBeenCalledTimes(1);
        expect(hooks.reject).not.toHaveBeenCalled();
        expect(said()!.textContent).toBe("Approved. 2 of 3 have approved.");
    });

    it("Reject is said on the list it goes back to", async () => {
        const hooks = await approving({}, null);
        hooks.reject = vi.fn(async () => {});
        await press(`.decide [data-do="reject"]`);
        expect(hooks.reject).toHaveBeenCalledWith(7, "");
        expect(location.hash).toBe(`#/${ACCOUNT}/waiting`);
        expect(said()!.textContent).toBe("Rejected.");
        expect(hooks.approve).not.toHaveBeenCalled();
    });
});

describe("the page's own moves: the address is set and the page drawn by the page itself, told of no change of the fragment", () => {
    const [PEOPLE, WAITING, ONE] = [`#/${ACCOUNT}/people`, `#/${ACCOUNT}/waiting`, `#/${ACCOUNT}/waiting/7`];
    const fragment = (to: unknown) => new URL(String(to), location.href).hash;
    let push: ReturnType<typeof vi.spyOn>;
    let replace: ReturnType<typeof vi.spyOn>;
    /** The entries the page added to the tab's history, and the addresses it put in the place of the one it was at. */
    const entries = () => ({ added: push.mock.calls.map((call) => fragment(call[2])), inPlace: replace.mock.calls.map((call) => fragment(call[2])) });
    /** What is drawn: the tab, the tab its row shows as the one that is on, and what is under it. */
    const drawn = () => [
        q("#tab")?.dataset.tab,
        all(".ptabs .tab.on").map((tab) => tab.dataset.tab).join(),
        q(".told") ? "the proposal" : q(`[data-proposal="7"]`) ? "the list" : q(`[data-card="nothing-waiting"]`) ? "nothing waiting" : q(`[data-card="no-record"]`) ? "the people" : "nothing",
    ];
    /** The hooks of the account with proposal 7 open (the People tab is drawn for an account the service has no record of). */
    const open = () => hooksOf([proposal()], { record: async () => null });
    /** The address as a browser leaves it at Back, Forward or a typed one, BEFORE it says so: put there with no word to the page. */
    const browserPuts = (hash: string) => (Object.getPrototypeOf(history).replaceState as History["replaceState"]).call(history, null, "", hash);
    const told = async (word: "popstate" | "hashchange") => {
        window.dispatchEvent(new Event(word));
        await settle();
    };

    beforeEach(() => {
        deaf = true;
        [push, replace] = [vi.spyOn(history, "pushState"), vi.spyOn(history, "replaceState")];
    });
    afterEach(() => {
        deaf = false;
        push.mockRestore();
        replace.mockRestore();
    });

    for (const [row, where] of [[".ptabs", "at the top"], [".sa-tabs", "at the foot"]] as const)
        it(`a tab of the row ${where}: its address, its tab drawn, one entry more`, async () => {
            await show(open());
            expect([location.hash, drawn(), entries()]).toEqual([WAITING, ["waiting", "waiting", "the list"], { added: [], inPlace: [] }]);
            await press(`${row} [data-tab="people"]`);
            expect([location.hash, drawn(), entries()]).toEqual([PEOPLE, ["people", "people", "the people"], { added: [PEOPLE], inPlace: [] }]);
            await press(`${row} [data-tab="waiting"]`);
            expect([location.hash, drawn(), entries()]).toEqual([WAITING, ["waiting", "waiting", "the list"], { added: [PEOPLE, WAITING], inPlace: [] }]);
        });

    it("the tab that is on, pressed: no entry, and nothing is drawn anew", async () => {
        await show(open());
        const there = q("#tab");
        await press(`.ptabs [data-tab="waiting"]`);
        await press(`.sa-tabs [data-tab="waiting"]`);
        expect([location.hash, entries(), q("#tab") === there]).toEqual([WAITING, { added: [], inPlace: [] }, true]);
    });

    it("\"Review\" on a card: the proposal's own address and page, one entry more; \"‹ Waiting\" there: the list's, one entry more", async () => {
        await show(open());
        await press(`[data-proposal="7"] [data-do="open"]`);
        expect([location.hash, drawn(), entries()]).toEqual([ONE, ["waiting", "waiting", "the proposal"], { added: [ONE], inPlace: [] }]);
        expect(q("button.back")!.textContent).toBe("‹ Waiting");
        await press("button.back");
        expect([location.hash, drawn(), entries()]).toEqual([WAITING, ["waiting", "waiting", "the list"], { added: [ONE, WAITING], inPlace: [] }]);
    });

    it("\"Reject\" on the proposal's own page: back on the list, which is drawn and says \"Rejected.\", one entry more", async () => {
        const waiting = [proposal()];
        await show(hooksOf(waiting, { reject: vi.fn(async () => void waiting.splice(0)) }), ONE);
        expect(drawn()).toEqual(["waiting", "waiting", "the proposal"]);
        await press(`.decide [data-do="reject"]`);
        expect([location.hash, drawn(), said()?.textContent, entries()]).toEqual([WAITING, ["waiting", "waiting", "nothing waiting"], "Rejected.", { added: [WAITING], inPlace: [] }]);
    });

    it("Back and Forward: told that the tab moved (popstate), the page draws what the address it is at now asks for", async () => {
        await show(open());
        await press(`[data-proposal="7"] [data-do="open"]`);
        // BACK: the address is the entry's before; then the browser's word. Until that word, what was drawn stays.
        browserPuts(WAITING);
        await settle();
        expect(drawn()).toEqual(["waiting", "waiting", "the proposal"]);
        await told("popstate");
        expect([location.hash, drawn()]).toEqual([WAITING, ["waiting", "waiting", "the list"]]);
        // FORWARD.
        browserPuts(ONE);
        await told("popstate");
        expect([location.hash, drawn()]).toEqual([ONE, ["waiting", "waiting", "the proposal"]]);
        // (Neither added an entry of the page's own.)
        expect(entries()).toEqual({ added: [ONE], inPlace: [] });
    });

    it("a browser tells of one Back by two words (popstate, then hashchange): the page is drawn for it once", async () => {
        const hooks = await show(open());
        await press(`[data-proposal="7"] [data-do="open"]`);
        browserPuts(WAITING);
        await settle();
        const asked = hooks.describe.mock.calls.length;
        deaf = false;
        window.dispatchEvent(new Event("popstate"));
        window.dispatchEvent(new Event("hashchange"));
        await settle();
        // (The list asks what its one proposal would do once each time it is drawn.)
        expect([drawn(), hooks.describe.mock.calls.length - asked]).toEqual([["waiting", "waiting", "the list"], 1]);
    });

    it("an address the browser itself changes (one typed over this one) is drawn as before: told by hashchange alone", async () => {
        await show(open());
        browserPuts(PEOPLE);
        await settle();
        expect(drawn()).toEqual(["waiting", "waiting", "the list"]);
        deaf = false;
        await told("hashchange");
        expect([location.hash, drawn(), entries()]).toEqual([PEOPLE, ["people", "people", "the people"], { added: [], inPlace: [] }]);
    });
});
