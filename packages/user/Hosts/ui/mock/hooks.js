// DUMMY HOOKS for the Hosts page's mock: what the page would ask the app's plugin and client plugin, answered
// from a small model in this file. NOTHING HERE TALKS TO A NETWORK: the page is drawn first so that it can be
// changed before anything is built. (The service has what these stand for: register, setListing, setKey,
// addDomain; setMyHosts, setCap and the advance payment's address. There is no page for them yet.)
//
// The address plays the cast:  ?me=<person>  &as=<account acted as, or none>
//                              &scheme=dark|light (none: the device decides, as "Auto" does)
const here = new URLSearchParams(location.search);
export const me = here.get("me") ?? "alice";
export const acting = here.get("as") ?? "";
export const scheme = here.get("scheme");

/** `approvers`: a shared account (it sends by proposal); none: one person's account. */
const ACCOUNTS = { larimerllc: { approvers: ["alice", "bob", "carol"], needed: 2 } };
const acme = { account: "acmehost", name: "Acme Hosting", offers: ["Files", "Mailbox"], countries: "DE, CH", verified: true, price: "0.50 PSI for 1 GB a month", notice: "30 days" };
const model = {
    alice: [{ ...acme, balance: "12.40", used: "0.86", limit: "3.00" }],
    larimerllc: [{ ...acme, balance: "40.00", used: "0.02", limit: "5.00" }],
};

const NAMES = { alphaprod: "Alpha", betaprod: "Beta", northhost: "North Host", acmehost: "Acme Hosting", southhost: "South Host", oldhost: "Old Host", tinyhost: "Tiny Host" };
const UPSTREAMS = [
    { account: "alphaprod", name: "Alpha", role: "producer", state: "0.50", replay: "1.50" },
    { account: "betaprod", name: "Beta", role: "producer", state: "0.60", replay: "1.20" },
    { account: "northhost", name: "North Host", role: "provider", state: "0.20", replay: "0.80" },
];
/** `?state=`: new (nothing asked) | pending (asked two) | partly (one of them approved). */
const START = { pending: ["waiting", "waiting"], partly: ["approved", "waiting"], connected: ["approved", "approved"] }[here.get("state")];
const asks = START ? { acmehost: [{ through: "northhost", kind: "state", state: START[0] }, { through: "betaprod", kind: "state", state: START[1] }] } : {};
const below = {
    northhost: [
        { account: "southhost", name: "South Host", kind: "replay", status: "sync", ms: 23, behind: 0 },
        { account: "tinyhost", name: "Tiny Host", kind: "state", status: "behind", ms: 180, behind: 12 },
        { account: "oldhost", name: "Old Host", kind: "state", status: "off", since: "Dec 13, 14:02" },
    ],
};
const TREE = [
    { account: "alphaprod", name: "Alpha", role: "producer", status: "sync", below: [
        { account: "northhost", name: "North Host", role: "provider", kind: "replay", status: "sync", ms: 18, below: [
            { account: "acmehost", name: "Acme Hosting", role: "provider", kind: "state", status: "sync", ms: 41, below: [{ account: "alice", name: "alice", role: "person", status: "sync", ms: 35, below: [] }] },
            { account: "southhost", name: "South Host", role: "provider", kind: "replay", status: "sync", ms: 23, below: [] },
            { account: "tinyhost", name: "Tiny Host", role: "provider", kind: "state", status: "behind", behind: 12, ms: 180, below: [] },
            { account: "oldhost", name: "Old Host", role: "provider", kind: "state", status: "off", since: "Dec 13, 14:02", below: [] },
        ] },
    ] },
    { account: "betaprod", name: "Beta", role: "producer", status: "sync", below: [{ account: "acmehost", name: "Acme Hosting", role: "provider", kind: "state", status: "sync", ms: 66, again: true, below: [] }] },
];

/** The network as a terminal would print it (the mock of `clpsi open hosts`, Network). */
export const terminal = () => {
    const mark = { sync: "in sync", behind: "behind", off: "disconnected" };
    const lines = [` clpsi  hosts │ ${me} @ network`, "Network: who connects through whom, from the producers down", ""];
    const walk = (n, depth) => {
        const said = n.status === "behind" ? `behind ${n.behind} blocks` : n.status === "off" ? `disconnected since ${n.since}` : mark[n.status];
        lines.push(`${"  ".repeat(depth)}${n.status === "sync" ? "+" : n.status === "behind" ? "~" : "x"} ${`${n.account}${n.account === me ? " (you)" : ""}`.padEnd(22 - depth * 2)} ${n.role.padEnd(9)} ${said.padEnd(34)}${n.ms ? `${n.ms} ms` : ""}${n.again ? "   (also above)" : ""}`);
        n.below.forEach((b) => walk(b, depth + 1));
    };
    TREE.forEach((n) => walk(n, 0));
    return [...lines, "", "  + in sync   ~ behind   x disconnected: what the one above says of each", "", " r: read again   Esc: leave"].join("\n");
};

export const hooks = {
    /** The account the page is for: the one acted as, or the person. */
    account: () => acting || me,
    /** How the account sends: `{ shared, needed, of }`. */
    sends(account) {
        const a = ACCOUNTS[account] ?? {};
        return a.approvers ? { shared: true, needed: a.needed, of: a.approvers.length } : { shared: false };
    },
    /** The account's providers, with what it paid each in advance, this month's use and its monthly limit. */
    providers: (account) => model[account] ?? [],
    /** The most `provider` may take from the account in a month, sent AS the account. */
    setLimit(account, provider, limit) {
        if (hooks.sends(account).shared) return { kind: "proposed" };
        hooks.providers(account).find((p) => p.account === provider).limit = limit;
        return { kind: "done" };
    },
    /** Pays `amount` to `provider` in advance, sent AS the account. */
    pay(account, provider, amount) {
        if (hooks.sends(account).shared) return { kind: "proposed" };
        const p = hooks.providers(account).find((x) => x.account === provider);
        p.balance = (Number(p.balance) + Number(amount)).toFixed(2);
        return { kind: "done" };
    },
    // ---- THE NETWORK OF PROVIDERS (the owner's TODO, issue 2331 section 2c; nothing of it is built) ----
    // A provider registers UNDER one or more that exist (producers or providers); each of those approves it
    // before it may connect, and from then says whether it is in sync, behind or disconnected. A provider is one
    // of two kinds, which the one it connects through knows: `state` (it is sent each block's changes: "delta
    // state") or `replay` (it runs every action itself: "action replay"). Each lists a fee a day for either.
    /** Who a new provider may ask to connect through, with their fee a day for each kind. */
    upstreams: () => UPSTREAMS,
    /**
     * What `account`'s registration waits for or has: one line per provider it asked to connect through.
     * `state`: "waiting" | "approved" | "declined".
     */
    asked: (account) => (asks[account] ??= []),
    /** Registers `account` as PENDING under `through`, as `kind`, with its own fees a day. Nobody approves the registration itself. */
    register(account, through, kind, fees) {
        asks[account] = through.map((u) => ({ through: u, kind, state: "waiting" }));
        return { kind: "done", fees };
    },
    /** THE OTHER SIDE: who asks to connect through `account`. */
    asking: (account) => Object.entries(asks).flatMap(([who, list]) => list.filter((x) => x.through === account && x.state === "waiting").map((x) => ({ who, kind: x.kind }))),
    /** `account` approves or declines `who`. Its own send; for a shared account a proposal as any other. */
    answer(account, who, yes) {
        const line = (asks[who] ?? []).find((x) => x.through === account);
        if (line) line.state = yes ? "approved" : "declined";
        if (yes) (below[account] ??= []).push({ account: who, name: NAMES[who] ?? who, kind: line?.kind ?? "state", status: "sync", ms: 41, behind: 0 });
        return { kind: "done" };
    },
    /** Who connects through `account`, and what it says of each: "sync" | "behind" (how many blocks) | "off" (since when). */
    connected: (account) => below[account] ?? [],
    /** The whole tree, from the producers down: `{ account, name, role, status, ms, kind, below: [...] }`. */
    network: () => TREE,
    nameOf: (account) => NAMES[account] ?? account,
    /** A provider's registration as the page would read it from the node and the network (all made up). */
    provider: () => ({ account: "acmehost", nodeKey: "02a1 7f3c 99e0 … 41bd", domain: "files.acme.example", answers: true }),
};
