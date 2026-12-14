// DUMMY HOOKS for the mock of sharing in Files (change.html): who can view and who can edit a folder or a file,
// and the other side, "Shared with you". Everything the page shows or does goes through `hooks`; nothing talks
// to a network, NONE OF IT IS BUILT, and the people, accounts, folders and files are made up. The shapes here
// are the proposal.
//
// ONE MODEL: a share is (owner account, path of a folder or file) → person, level ("view" or "edit"). A shared
// account letting a person edit one folder and one person sharing a file with another are the same thing; only
// how the owner's send goes differs (at once, or a proposal that waits for the account's approvers).
//
// The address plays the cast:  ?me=<person>  &as=<account acted as, or none>  &state=<a starting state below>
//                              &scheme=dark|light (none: the device decides, as "Auto" does)
const here = new URLSearchParams(location.search);
export const me = here.get("me") ?? "alice";
export const acting = here.get("as") ?? "";
export const scheme = here.get("scheme");

/** `approvers`: a shared account (what it sends waits for its approvers); none: one person's account. */
const ACCOUNTS = {
    larimerllc: { approvers: ["alice", "bob", "carol"], needed: 2, provider: "acmehost", used: "13 MB", limit: "1 GB" },
    alice: { provider: "acmehost", used: "1.9 GB", limit: "5 GB" },
    bob: { provider: "acmehost", used: "300 MB", limit: "5 GB" },
    dave: { provider: "northhost", used: "1.4 GB", limit: "2 GB" },
};
const ITEMS = {
    larimerllc: [
        { path: "finance", kind: "folder", items: 14, size: "3.1 MB" },
        { path: "finance/2026", kind: "folder", items: 6, size: "1.2 MB" },
        { path: "docs", kind: "folder", items: 31, size: "8.4 MB" },
        { path: "site", kind: "folder", items: 9, size: "640 KB" },
    ],
    alice: [
        { path: "trips", kind: "folder", items: 48, size: "220 MB" },
        { path: "notes", kind: "folder", items: 12, size: "90 KB", sealed: true },
        { path: "report.pdf", kind: "file", size: "1.1 MB", sealed: true },
        // (Kept on the network itself, not at a provider: the SAME share, the same sheet.)
        { path: "recipes", kind: "folder", items: 7, size: "40 KB", kept: "network" },
    ],
    bob: [{ path: "music", kind: "folder", items: 80, size: "300 MB" }],
    dave: [
        { path: "photos", kind: "folder", items: 212, size: "1.4 GB" },
        { path: "report.pdf", kind: "file", size: "400 KB" },
    ],
};
const STATES = {
    // Nothing is shared with anybody.
    empty: { shares: [], everyone: {}, waiting: [], opened: [] },
    // alice asked, as larimerllc, to be able to edit finance; nobody else has approved.
    proposed: { shares: [], everyone: {}, waiting: [{ id: 7, account: "larimerllc", path: "finance", who: "alice", level: "edit", by: "alice", approved: ["alice"] }], opened: [] },
    // larimerllc: alice can edit finance, bob can view docs, site is public. alice shared her folder trips (can
    // edit) and her sealed report.pdf (can view) with bob; dave, at another provider, shared his own report.pdf.
    shared: {
        shares: [
            { account: "larimerllc", path: "finance", who: "alice", level: "edit", since: "Dec 14", by: ["alice", "bob"] },
            { account: "larimerllc", path: "docs", who: "bob", level: "view", since: "Dec 10", by: ["bob", "carol"] },
            { account: "alice", path: "trips", who: "bob", level: "edit", since: "Dec 12", by: ["alice"] },
            { account: "alice", path: "report.pdf", who: "bob", level: "view", since: "Dec 13", by: ["alice"] },
            { account: "dave", path: "report.pdf", who: "bob", level: "view", since: "Dec 9", by: ["dave"] },
            { account: "alice", path: "recipes", who: "bob", level: "edit", since: "Dec 11", by: ["alice"] },
        ],
        everyone: { "larimerllc/site": "public" },
        waiting: [],
        opened: [],
    },
};
// bob asked, as larimerllc, to unshare finance with alice.
STATES.removing = { ...STATES.shared, waiting: [{ id: 9, account: "larimerllc", path: "finance", who: "alice", level: "", by: "bob", approved: ["bob"] }] };
const model = structuredClone(STATES[here.get("state") ?? "empty"] ?? STATES.empty);
const within = (path, folder) => path === folder || path.startsWith(`${folder}/`);

export const hooks = {
    /** The account whose files are shown: the one acted as, or the person. */
    account: () => acting || me,
    /** How the account sends: `{ shared, needed, of, approvers }`. */
    sends(account) {
        const a = ACCOUNTS[account] ?? {};
        return a.approvers ? { shared: true, needed: a.needed, of: a.approvers.length, approvers: a.approvers } : { shared: false };
    },
    /** The account's storage: what it uses, the limit it set itself, and who keeps it. */
    space: (account) => ({ used: ACCOUNTS[account]?.used ?? "0", limit: ACCOUNTS[account]?.limit ?? "", provider: ACCOUNTS[account]?.provider ?? "" }),
    items: (account) => ITEMS[account] ?? [],
    item: (account, path) => (ITEMS[account] ?? []).find((i) => i.path === path) ?? { path, kind: "folder", items: 0, size: "" },
    /**
     * The people `path` is shared with, their level ("edit" or "view"), and for a share that comes from a folder
     * above, that folder (`from`). A person's higher level wins.
     */
    people(account, path) {
        return model.shares.filter((g) => g.account === account && within(path, g.path)).map((g) => ({ ...g, from: g.path === path ? "" : g.path }));
    },
    /** What everybody else may do with `path`: "none", "signed" (anyone signed in can view) or "public". */
    everyone: (account, path) => model.everyone[`${account}/${path}`] ?? "none",
    /** What waits for the account's approvers (about `path`, or all of it). */
    waiting: (account, path) => model.waiting.filter((p) => p.account === account && (path === undefined || p.path === path)),
    /**
     * THE OTHER SIDE: what others shared with `person`, each with whose it is, the level, whether it is sealed,
     * who keeps it, and whether the person has to open it from that provider a first time (`first`).
     */
    sharedWith(person) {
        const mine = ACCOUNTS[person]?.provider;
        return model.shares
            .filter((g) => g.who === person)
            .map((g) => ({ ...g, ...hooks.item(g.account, g.path), provider: ACCOUNTS[g.account].provider, first: ACCOUNTS[g.account].provider !== mine && !model.opened.includes(ACCOUNTS[g.account].provider) }));
    },
    /** Opening something kept at another provider: the person is signed in there once. */
    openAt(provider) {
        if (!model.opened.includes(provider)) model.opened.push(provider);
        return { kind: "done" };
    },
    exists: (name) => /^[a-z][a-z0-9-]{0,17}$/.test(name) && !["nobody", "ghost"].includes(name),
    /**
     * Shares `path` with `who` at `level` ("edit", "view", or "" to unshare), sent AS the owner. One person's
     * account: done at once. A shared account: the send becomes a proposal and the answer's kind is `proposed`,
     * as every app's send in a role is.
     */
    share(account, path, who, level) {
        if (hooks.sends(account).shared) {
            model.waiting.push({ id: 7 + model.waiting.length, account, path, who, level, by: me, approved: [me] });
            return { kind: "proposed" };
        }
        model.shares = model.shares.filter((g) => !(g.account === account && g.path === path && g.who === who));
        if (level) model.shares.push({ account, path, who, level, since: "today", by: [account] });
        return { kind: "done" };
    },
    /** What everybody else may do, set the same way. */
    setEveryone(account, path, level) {
        if (hooks.sends(account).shared) {
            model.waiting.push({ id: 7 + model.waiting.length, account, path, everyone: level, by: me, approved: [me] });
            return { kind: "proposed" };
        }
        model.everyone[`${account}/${path}`] = level;
        return { kind: "done" };
    },
    /** An approver approves; with enough approvals it is sent as the account. */
    approve(id) {
        const p = model.waiting.find((x) => x.id === id);
        if (!p || p.approved.includes(me)) return { kind: "refused" };
        p.approved.push(me);
        if (p.approved.length < ACCOUNTS[p.account].needed) return { kind: "approved" };
        model.waiting.splice(model.waiting.indexOf(p), 1);
        if (p.everyone) model.everyone[`${p.account}/${p.path}`] = p.everyone;
        else {
            model.shares = model.shares.filter((g) => !(g.account === p.account && g.path === p.path && g.who === p.who));
            if (p.level) model.shares.push({ account: p.account, path: p.path, who: p.who, level: p.level, since: "today", by: [...p.approved] });
        }
        return { kind: "sent" };
    },
    /** The person takes something off their own "Shared with you": their own send, nobody's approval. */
    leave(account, path) {
        model.shares = model.shares.filter((g) => !(g.account === account && g.path === path && g.who === me));
        return { kind: "done" };
    },
    /** The person adds a file to a folder they can edit: it is stored in the OWNER's space. */
    add: (account, path, name) => ({ kind: "done", name, uses: account }),
};

const LEVEL = { edit: "can edit", view: "can view" };
/** The same lists as a terminal would print them (the mock of `clpsi open ipfs`). */
export const terminal = (account, path) => {
    const head = ` clpsi  ipfs │ ${me} @ network${acting ? `   acting as ${acting}` : ""}`;
    const foot = ["", "  Nothing is changed from here: open Share in Files in the browser.", "", " r: read again   Esc: leave"];
    if (!path) {
        const lines = [head, "Files: Shared with you", "", "  NAME           FROM         YOU         KEPT AT       USES"];
        for (const g of hooks.sharedWith(me)) lines.push(`  ${g.path.split("/").at(-1).padEnd(14)} ${g.account.padEnd(12)} ${LEVEL[g.level].padEnd(11)} ${g.provider.padEnd(13)} ${g.level === "edit" ? `${g.account}'s storage` : "-"}`);
        return [...lines, ...foot].join("\n");
    }
    const how = hooks.sends(account);
    const lines = [head, `Files: ${account} › ${path.split("/").join(" › ")}`, "", "Shared with"];
    lines.push(how.shared ? `  ${account.padEnd(12)} owner     a change of this list needs ${how.needed} of its ${how.of} approvers` : `  ${account.padEnd(12)} owner`);
    for (const g of hooks.people(account, path)) lines.push(`  ${g.who.padEnd(12)} ${LEVEL[g.level].padEnd(10)}${g.from ? `from ${g.from}` : `since ${g.since}`}`);
    for (const p of hooks.waiting(account, path)) if (p.who) lines.push(`! ${p.who.padEnd(12)} ${p.level ? LEVEL[p.level] : "unshare"}    waiting for approval, ${p.approved.length} of ${how.needed} (proposed by ${p.by})`);
    const all = hooks.everyone(account, path);
    lines.push(`  everyone else  ${all === "public" ? `can view (public; ${account} pays for their reads)` : all === "signed" ? "can view when signed in" : "nothing"}`);
    return [...lines, ...foot].join("\n");
};
