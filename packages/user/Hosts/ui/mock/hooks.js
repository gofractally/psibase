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
const acme = { account: "acmehosting", name: "Acme Hosting", offers: ["Files", "Mailbox"], countries: "DE, CH", verified: true, price: "0.50 PSI for 1 GB a month", notice: "30 days" };
const model = {
    alice: [{ ...acme, balance: "12.40", used: "0.86", limit: "3.00" }],
    larimerllc: [{ ...acme, balance: "40.00", used: "0.02", limit: "5.00" }],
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
    /** A provider's registration as the page would read it from the node and the network (all made up). */
    provider: () => ({ account: "acmehosting", nodeKey: "02a1 7f3c 99e0 … 41bd", domain: "files.acme.example", answers: true }),
};
