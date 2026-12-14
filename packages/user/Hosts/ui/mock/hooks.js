// DUMMY HOOKS for the Hosts page's mock: what the page would ask the app's plugin and client plugin, answered
// from a small model in this file. NOTHING HERE TALKS TO A NETWORK, and none of these methods exists in the
// service yet: the page is drawn first so that it can be changed before anything is built.
//
// The address plays the cast:  ?me=<person>  &as=<account acted as, or none>  &state=<a starting state below>
//                              &scheme=dark|light (none: the device decides, as "Auto" does)
const here = new URLSearchParams(location.search);
export const me = here.get("me") ?? "alice";
export const acting = here.get("as") ?? "";
export const scheme = here.get("scheme");

/** The accounts of the story. `approvers`: a shared account (it sends by proposal); none: one person's account. */
const ACCOUNTS = {
    larimerllc: { approvers: ["alice", "bob", "carol"], needed: 2 },
    alice: {},
    bob: {},
    carol: {},
    dave: {},
};
const STATES = {
    // larimerllc has listed nobody.
    empty: { writers: {}, waiting: [] },
    // alice asked, as larimerllc, to be listed; bob or carol has not approved yet.
    proposed: { writers: {}, waiting: [{ id: 7, account: "larimerllc", add: "alice", by: "alice", approved: ["alice"] }] },
    // alice is listed.
    listed: { writers: { larimerllc: [{ who: "alice", since: "Dec 14", by: ["alice", "bob"] }] }, waiting: [] },
    // bob asked, as larimerllc, to take alice off the list.
    removing: { writers: { larimerllc: [{ who: "alice", since: "Dec 14", by: ["alice", "bob"] }] }, waiting: [{ id: 9, account: "larimerllc", remove: "alice", by: "bob", approved: ["bob"] }] },
    // dave, one person, let erin write his files.
    own: { writers: { dave: [{ who: "erin", since: "Dec 12", by: ["dave"] }] }, waiting: [] },
};
const model = structuredClone(STATES[here.get("state") ?? "empty"] ?? STATES.empty);

export const hooks = {
    /** The account the page is for: the one acted as, or the person. */
    account: () => acting || me,
    /** How the account sends: `{ shared, needed, of }`. */
    sends(account) {
        const a = ACCOUNTS[account] ?? {};
        return a.approvers ? { shared: true, needed: a.needed, of: a.approvers.length } : { shared: false };
    },
    /** Who may write files for `account`: `[{ who, since, by }]`. */
    writers: (account) => model.writers[account] ?? [],
    /** The accounts `person` may write files for. */
    writesFor: (person) => Object.entries(model.writers).filter(([, list]) => list.some((w) => w.who === person)).map(([account]) => account),
    /** What waits for approval about `account`'s list. */
    waiting: (account) => model.waiting.filter((p) => p.account === account),
    /** Whether `name` is an account (the real page asks the network). */
    exists: (name) => /^[a-z][a-z0-9-]{0,17}$/.test(name) && !["nobody", "ghost"].includes(name),
    /**
     * Lists `who` for `account`, sent AS the account. One person's account: done at once. A shared account: the
     * send becomes a proposal, and the answer is of the kind `proposed`, as every app's send in a role is.
     */
    add(account, who) {
        const how = hooks.sends(account);
        if (!how.shared) {
            (model.writers[account] ??= []).push({ who, since: "today", by: [account] });
            return { kind: "done" };
        }
        model.waiting.push({ id: 7 + model.waiting.length, account, add: who, by: me, approved: [me] });
        return { kind: "proposed" };
    },
    remove(account, who) {
        const how = hooks.sends(account);
        if (!how.shared) {
            model.writers[account] = hooks.writers(account).filter((w) => w.who !== who);
            return { kind: "done" };
        }
        model.waiting.push({ id: 7 + model.waiting.length, account, remove: who, by: me, approved: [me] });
        return { kind: "proposed" };
    },
    /** An approver approves what waits; with enough approvals it is sent as the account. */
    approve(id) {
        const p = model.waiting.find((x) => x.id === id);
        if (!p || p.approved.includes(me)) return { kind: "refused" };
        p.approved.push(me);
        if (p.approved.length < ACCOUNTS[p.account].needed) return { kind: "approved" };
        model.waiting.splice(model.waiting.indexOf(p), 1);
        if (p.add) (model.writers[p.account] ??= []).push({ who: p.add, since: "today", by: [...p.approved] });
        else model.writers[p.account] = hooks.writers(p.account).filter((w) => w.who !== p.remove);
        return { kind: "sent" };
    },
    /** The writer takes herself off `account`'s list: her own send, no approvals. */
    leave(account) {
        model.writers[account] = hooks.writers(account).filter((w) => w.who !== me);
        return { kind: "done" };
    },
    /** A provider's registration as the page would read it from the node and the network (all made up). */
    provider: () => ({ account: "acmehosting", nodeKey: "02a1 7f3c 99e0 … 41bd", domain: "files.acme.example", answers: true }),
};
