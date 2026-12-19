// THE PAGE THAT TAKES AN APPROVAL, drawn in happy-dom: the account page's own module
// (packages/system/AuthSig/ui/site/main.js, which draws the shared account's page too) over hooks the test answers.
// No browser, no plugin, no node. What is held here is what the page DRAWS and what it ASKS of its hooks:
//
//   - a card in the list has one control, "Review", and it opens the proposal's own page;
//   - what is approved is drawn in full from `hooks.describe`, every action, every line, with what it is now;
//   - words somebody wrote (the proposer's reason, a label, another service's line) are set apart as theirs and are
//     never a title or a line of the page's own;
//   - what an approver must know is in the same held box as the controls, before them;
//   - what is said after approving, for each way it can end.
//
// Whether the controls are IN THE WINDOW is a matter of layout: the walk on a node measures it
// (../../e2e/shared-account.mjs).
/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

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
    // (The person's level in an account: who may propose may send what it has approved.)
    mayAct: vi.fn(async () => "approve"),
    awaiting: async (who: string) => open.filter((p) => p.canStillApprove.includes(who)),
    proposedBy: async (who: string) => open.filter((p) => p.proposer === who),
    proposalsOf: async () => open,
    history: async () => [],
    readyOf: async () => open.filter((p) => p.complete),
    proposal: async (id: number) => open.find((p) => p.id === id) ?? null,
    describe: vi.fn(async () => structuredClone(RECORD)),
    approve: vi.fn(async () => false),
    approveAndSend: vi.fn(async () => ({ sent: true, complete: true })),
    sendPreApproved: vi.fn(async () => {}),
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
        for (const sends of ["approve", "approveAndSend", "sendPreApproved", "reject", "withdraw"]) expect(hooks[sends], sends).not.toHaveBeenCalled();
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

    it("says who pays: whoever presses, for the approval and for the send; no account is named as paying", async () => {
        await open({ approvals: 2, approvalsNeeded: 3, approved: [{ member: "alice", when: new Date() }, { member: "carol", when: new Date() }], canStillApprove: [ME] });
        expect(texts(".pays")).toEqual(["Approving and sending use your fuel."]);
        expect(ownWords()).not.toMatch(/fuel of|charged to/);
    });

    it("gives whoever cannot approve it no approving control", async () => {
        await open({ canStillApprove: ["carol"] });
        expect(texts(".decide .finish button")).toEqual([]);
        await open({ proposer: ME, approved: [{ member: ME, when: new Date() }], canStillApprove: ["alice", "carol"] });
        expect(texts(".decide .finish button")).toEqual(["Withdraw"]);
    });
});

describe("after Approve is pressed", () => {
    /** A proposal that `ME` can approve; once approved (alone, or with its send) it is as `after` says. */
    const approving = async (before: Record<string, unknown>, after: Record<string, unknown> | null, hooks: Record<string, any>) => {
        const first = proposal(before);
        let now: any = first;
        const mine = hooksOf([first], {
            proposal: async () => now,
            awaiting: async (who: string) => (now && now.canStillApprove.includes(who) ? [now] : []),
            proposalsOf: async () => (now ? [now] : []),
            readyOf: async () => (now && now.complete ? [now] : []),
            ...hooks,
        });
        for (const name of ["approve", "approveAndSend"]) {
            const real = mine[name];
            mine[name] = vi.fn(async (id: number) => {
                const answer = await real(id);
                now = after === null ? null : proposal({ ...before, ...after });
                return answer;
            });
        }
        await show(mine, `#/${ACCOUNT}/waiting/7`);
        return mine;
    };
    const two = { approvals: 2, approved: [{ member: "alice", when: new Date() }, { member: ME, when: new Date() }], canStillApprove: ["carol"] };
    const lastOne = { approvals: 2, approved: [{ member: "alice", when: new Date() }, { member: "carol", when: new Date() }], canStillApprove: [ME] };
    const three = { approvals: 3, complete: true, approved: [{ member: "alice", when: new Date() }, { member: "carol", when: new Date() }, { member: ME, when: new Date() }], canStillApprove: [] };
    /** What `approveAndSend` answers when the approval went alone and the send was refused with `words`. */
    const notSent = (words: string) => vi.fn(async () => ({ sent: false, complete: true, why: new Error(words) }));

    it("an approval that is not the last says \"Approved.\" with the new count, beside the controls, and sends nothing more", async () => {
        const hooks = await approving({}, two, { approve: vi.fn(async () => false) });
        await press(`.decide [data-do="approve"]`);
        expect(said()!.textContent).toBe("Approved. 2 of 3 have approved.");
        expect(said()!.closest(".decide")).not.toBeNull();
        expect(said()!.classList.contains("bad")).toBe(false);
        expect(hooks.approve).toHaveBeenCalledTimes(1);
        expect(hooks.approve).toHaveBeenCalledWith(7);
        expect(hooks.approveAndSend).not.toHaveBeenCalled();
        expect(hooks.sendPreApproved).not.toHaveBeenCalled();
        // The proposal is still open and is shown as it is now: nothing more for this person to press.
        expect(texts(".decide .finish button")).toEqual([]);
    });

    it("the approval that completes it is ONE send of the person's, the approval with the send, and says \"Approved and sent.\"", async () => {
        const hooks = await approving(lastOne, null, {});
        await press(`.decide [data-do="approve"]`);
        expect(said()!.textContent).toBe("Approved and sent.");
        expect(said()!.classList.contains("bad")).toBe(false);
        expect(hooks.approveAndSend).toHaveBeenCalledTimes(1);
        expect(hooks.approveAndSend).toHaveBeenCalledWith(7);
        // Nothing else was sent for it: no approval of its own, no second send.
        expect(hooks.approve).not.toHaveBeenCalled();
        expect(hooks.sendPreApproved).not.toHaveBeenCalled();
    });

    it("an approval that counted while its send was refused says both, in plain words, and \"Send now\" stays: the send alone, the presser's", async () => {
        const refused = vi.fn(async () => {
            throw new Error(`node-refused: ${ME} has insufficient resource balance`);
        });
        const hooks = await approving(lastOne, three, { approveAndSend: notSent("chain: the matter is closed"), sendPreApproved: refused });
        await press(`.decide [data-do="approve"]`);
        expect(said()!.textContent).toBe("Approved. 3 of 3 have approved. Not sent: the matter is closed.");
        expect(said()!.closest(".decide")).not.toBeNull();
        expect(said()!.classList.contains("bad")).toBe(true);
        expect(page().textContent).not.toMatch(/chain:|Not done|Not approved/);
        expect(texts(".decide .finish button")).toEqual(["Send now"]);
        expect(hooks.approveAndSend).toHaveBeenCalledTimes(1);
        expect(refused).not.toHaveBeenCalled();
        // "Send now" is the send alone (the approval is there), and what it is refused for is said the same way: the
        // one who pressed is the one who pays, and is the one out of fuel.
        await press(`.decide [data-do="send"]`);
        expect(refused).toHaveBeenCalledTimes(1);
        expect(refused).toHaveBeenCalledWith(7);
        expect(hooks.approveAndSend).toHaveBeenCalledTimes(1);
        expect(hooks.approve).not.toHaveBeenCalled();
        expect(said()!.textContent).toBe(`Not sent: ${ME} is out of fuel.`);
        expect(page().textContent).not.toMatch(/node-refused|insufficient resource balance/);
        expect(texts(".decide .finish button")).toEqual(["Send now"]);
    });

    it("a proposal that needs others still after the approval is not said to have failed: no \"Not sent\", no \"Send now\"", async () => {
        // (The page showed 2 of 3 and offered "Approve and send"; alice had taken hers back meanwhile. The two
        // together were refused, the approval went alone, and the service says 2 of 3.)
        const behind = { approvals: 2, approved: [{ member: "carol", when: new Date() }, { member: ME, when: new Date() }], canStillApprove: ["alice"] };
        const hooks = await approving(lastOne, behind, { approveAndSend: vi.fn(async () => ({ sent: false, complete: false })) });
        await press(`.decide [data-do="approve"]`);
        expect(said()!.textContent).toBe("Approved. 2 of 3 have approved.");
        expect(said()!.classList.contains("bad")).toBe(false);
        expect(said()!.dataset.kind).toBe("approved");
        expect(page().textContent).not.toMatch(/Not sent|Approved and sent/);
        expect(texts(".decide .finish button")).toEqual([]);
        expect(hooks.sendPreApproved).not.toHaveBeenCalled();
    });

    it("an \"Approve\" that turns out to complete it sends nothing the button did not say: it is ready, with \"Send now\"", async () => {
        const hooks = await approving({}, three, { approve: vi.fn(async () => true) });
        expect(texts(".decide .finish button")).toEqual(["Reject", "Approve"]);
        await press(`.decide [data-do="approve"]`);
        expect(said()!.textContent).toBe("Approved. 3 of 3 have approved.");
        expect(hooks.approve).toHaveBeenCalledTimes(1);
        expect(hooks.approveAndSend).not.toHaveBeenCalled();
        expect(hooks.sendPreApproved).not.toHaveBeenCalled();
        expect(texts(".decide .finish button")).toEqual(["Send now"]);
    });

    it("a refusal says its reason without the kind it travelled under, whatever the kind", async () => {
        await approving(lastOne, three, { approveAndSend: notSent("node-refused: rate: too many sends this minute") });
        await press(`.decide [data-do="approve"]`);
        expect(said()!.textContent).toBe("Approved. 3 of 3 have approved. Not sent: too many sends this minute.");
    });

    it("an approval that was refused says that it was not approved, and why, and nothing is sent", async () => {
        const refuse = () =>
            vi.fn(async () => {
                throw new Error("chain: you have already approved this");
            });
        for (const [before, sends] of [[lastOne, "approveAndSend"], [{}, "approve"]] as const) {
            const hooks = await approving(before, before, { [sends]: refuse() });
            await press(`.decide [data-do="approve"]`);
            expect(said()!.textContent, sends).toBe("Not approved: you have already approved this.");
            expect(said()!.classList.contains("bad"), sends).toBe(true);
            expect(page().textContent, sends).not.toMatch(/chain:|Approved\.|Not sent/);
            expect(hooks[sends], sends).toHaveBeenCalledTimes(1);
            expect(hooks[sends === "approve" ? "approveAndSend" : "approve"], sends).not.toHaveBeenCalled();
            expect(hooks.sendPreApproved, sends).not.toHaveBeenCalled();
        }
    });

    it("\"Send now\" on a proposal that is ready is the presser's own send, alone, and says \"Sent.\"", async () => {
        // (Ready when the page opens; this person approved nothing of it and may still send it.)
        const ready = { approvals: 3, complete: true, approved: [{ member: "alice", when: new Date() }, { member: "carol", when: new Date() }, { member: "dave", when: new Date() }], canStillApprove: [] };
        const first = proposal(ready);
        let now: any = first;
        const hooks = hooksOf([first], {
            proposal: async () => now,
            proposalsOf: async () => (now ? [now] : []),
            readyOf: async () => (now ? [now] : []),
            sendPreApproved: vi.fn(async () => void (now = null)),
        });
        await show(hooks, `#/${ACCOUNT}/waiting/7`);
        expect(texts(".decide .finish button")).toEqual(["Send now"]);
        await press(`.decide [data-do="send"]`);
        expect(hooks.sendPreApproved).toHaveBeenCalledTimes(1);
        expect(hooks.sendPreApproved).toHaveBeenCalledWith(7);
        expect(hooks.approve).not.toHaveBeenCalled();
        expect(hooks.approveAndSend).not.toHaveBeenCalled();
        expect(said()!.textContent).toBe("Sent.");
    });

    it("\"Send now\" is for a member who may propose or approve, whoever approved it; whoever may only look is shown that it is ready, and no control for it", async () => {
        // (Ready, approved by three others: this person approved nothing of it.)
        const ready = { approvals: 3, complete: true, approved: [{ member: "alice", when: new Date() }, { member: "carol", when: new Date() }, { member: "dave", when: new Date() }], canStillApprove: [] };
        for (const [level, controls] of [["approve", ["Send now"]], ["propose", ["Send now"]], ["view", []], ["none", []]] as const) {
            const hooks = hooksOf([proposal(ready)], { mayAct: vi.fn(async () => level) });
            await show(hooks, `#/${ACCOUNT}/waiting/7`);
            expect(texts(".decide .finish button"), level).toEqual(controls);
            // The proposal itself is shown to each of them as it is: what it would do, and who approved it.
            expect(q(".told .big-title")!.textContent, level).toBe(RECORD.title);
            expect(texts(".facts .who-row b"), level).toEqual(expect.arrayContaining(["alice", "carol", "dave"]));
            // The level is the person's own, in the proposal's own account.
            expect(hooks.mayAct, level).toHaveBeenCalledWith(ACCOUNT, ME);
            expect(hooks.sendPreApproved, level).not.toHaveBeenCalled();
        }
        // Whoever proposed it and may only look now keeps "Withdraw", and gets no "Send now" with it.
        for (const [level, controls] of [["view", ["Withdraw"]], ["propose", ["Withdraw", "Send now"]]] as const) {
            await show(hooksOf([proposal({ ...ready, proposer: ME })], { mayAct: vi.fn(async () => level) }), `#/${ACCOUNT}/waiting/7`);
            expect(texts(".decide .finish button"), level).toEqual(controls);
        }
    });

    it("no level is asked where nothing could be sent: in the list, of a proposal that still needs approvals, of one that ran out", async () => {
        const ready = { approvals: 3, complete: true, approved: [{ member: "alice", when: new Date() }, { member: "carol", when: new Date() }, { member: "dave", when: new Date() }], canStillApprove: [] };
        for (const [what, open, hash] of [
            ["the list", [proposal(ready)], `#/${ACCOUNT}/waiting`],
            ["needs approvals", [proposal()], `#/${ACCOUNT}/waiting/7`],
            ["ran out", [proposal({ ...ready, expired: true })], `#/${ACCOUNT}/waiting/7`],
        ] as const) {
            const hooks = await show(hooksOf([...open]), hash);
            expect(hooks.mayAct, what).not.toHaveBeenCalled();
            expect(all(`[data-do="send"]`), what).toEqual([]);
        }
    });

    it("one press is one approval with its send: the controls cannot be pressed again while it is on its way", async () => {
        let done: (became: { sent: boolean; complete: boolean }) => void = () => {};
        const hooks = await approving(lastOne, null, { approveAndSend: vi.fn(() => new Promise<{ sent: boolean; complete: boolean }>((resolve) => (done = resolve))) });
        q(`.decide [data-do="approve"]`)!.click();
        await settle();
        expect(all(".decide .finish button").map((b) => (b as HTMLButtonElement).disabled)).toEqual([true, true]);
        q(`.decide [data-do="approve"]`)!.click();
        q(`.decide [data-do="reject"]`)!.click();
        await settle();
        done({ sent: true, complete: true });
        await settle();
        expect(hooks.approveAndSend).toHaveBeenCalledTimes(1);
        expect(hooks.approve).not.toHaveBeenCalled();
        expect(hooks.reject).not.toHaveBeenCalled();
        expect(said()!.textContent).toBe("Approved and sent.");
    });

    it("one press is one approval: the controls cannot be pressed again while it is on its way", async () => {
        let done: (complete: boolean) => void = () => {};
        const hooks = await approving({}, two, { approve: vi.fn(() => new Promise<boolean>((resolve) => (done = resolve))) });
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
        const hooks = await approving({}, null, {});
        hooks.reject = vi.fn(async () => {});
        await press(`.decide [data-do="reject"]`);
        expect(hooks.reject).toHaveBeenCalledWith(7, "");
        expect(location.hash).toBe(`#/${ACCOUNT}/waiting`);
        expect(said()!.textContent).toBe("Rejected.");
        expect(hooks.approve).not.toHaveBeenCalled();
    });
});
