// THE DUMMY DATA LAYER: made-up servers, addresses, apps and reviews. Scenarios: typical (the host relays; two
// servers of the person's own, one off) · tested (both were tested: one answered, one refused the password) ·
// relay-only · host-no-relay (no host of the list offers a relay) · host-refused (the host stopped its relay: more
// is used there than is paid ahead plus what it lets run up) · host-down · none (no server of the person's own) ·
// not-kept (the list could not be written to the account's files) · installed (the app of the link is one of the
// person's already) · unknown-app (the store has no such app) · signed-out · slow · error.
import { act, answer, is, wait } from "../../../../../shared-ui/lib/dummy";

import { activityData, askedTx } from "./dummy-activity";
import type { Data, Fuel, Grants, HostRelay, KeyRow, Pending, Relays, Sent, Session, Spend, SpendAll, SpendLimit, StoreApp, TestVerdict } from "./api";

let relays: Relays = {
    servers: is("none")
        ? []
        : [
              { url: "stun:stun.home.example:3478", username: "", credential: "", on: true },
              { url: "turn:relay.home.example:5349?transport=tcp", username: "alice", credential: "x", on: is("tested") },
          ],
    first: "host",
    relayOnly: is("relay-only"),
};
const host = (): HostRelay =>
    is("host-no-relay") ? { name: null, offered: false, failure: null } : is("host-refused") ? { name: "Psiber", offered: true, failure: "no-allowance" } : is("host-down") ? { name: "Psiber", offered: true, failure: "host-unreachable" } : { name: "Psiber", offered: true, failure: null };
const TESTS: Record<string, TestVerdict> = {
    "stun:stun.home.example:3478": { ok: true, words: "It answered: it sees you at 203.0.113.7." },
    "turn:relay.home.example:5349?transport=tcp": { ok: false, words: "It answered, and refused the username or password." },
};

// FUEL LIMITS. Scenarios, the first transaction: typical · estimate-high (one transaction is a large share of the
// budget) · estimate-unavailable · low-fuel (the budget is more than the fuel held) · bundled-key. Asking again:
// budget-reached · rate-reached · over-left · ask-above (one transaction estimated above 0.1 PSI) · all-reached (all
// apps together used their 5 PSI). The limits panel: typical · none (every app is asked about) ·
// budget-reached · all-reached. The quota bar under the app in front: no-quota · low · half · near · reached. The fuel line: typical (idle) · one · burst · draining · limit · large.
const HOUR = 3600000;
const again = is("budget-reached", "rate-reached", "over-left", "ask-above", "all-reached");
let proposed: SpendLimit = { budget: "1", per: 86400, rate: 10 };
let all: SpendAll["limit"] = { budget: "5", per: 86400 };
let askAbove = "0.1";
/** The apps whose first transaction the person has answered, and the entries of those that have one. */
const quota = is("no-quota", "low", "half", "near", "reached");
const approved = new Set(is("none") ? [] : ["mail", "forum", "psitube", ...(again || quota || location.hash.startsWith("#settings") ? ["chat"] : [])]);
const limits: Record<string, SpendLimit> = is("none") ? {} : { mail: { budget: "0.20", per: 86400 }, forum: { budget: "2.00", per: 604800, rate: 30 }, psitube: { budget: "1", per: 86400, ask: true }, ...(is("no-quota") ? { chat: { budget: "1", per: 86400, ask: true } } : {}) };
const used: Record<string, string> = { chat: is("budget-reached", "reached") ? "1.00" : is("over-left") ? "0.95" : is("near") ? "0.93" : is("half") ? "0.50" : is("low") ? "0.08" : "0.31", mail: "0.02", forum: "1.10", psitube: "0.00" };
let grants: Grants = is("none")
    ? { reach: [], ring: [], media: [], hosts: [] }
    : {
          reach: [{ app: "chat", name: "Chat", on: true }, { app: "mail", name: "Mail", on: false }],
          ring: [{ app: "chat", name: "Chat", on: false }, { app: "mail", name: "Mail", on: false }],
          media: [{ app: "chat", name: "Chat", on: true }],
          hosts: [{ app: "psitube", name: "PsiTube", domain: "nordhost.example" }, { app: "ipfs", name: "Files", domain: "kumo.example" }],
      };
let keyRows: KeyRow[] = is("none") ? [] : [{ app: "chat", state: "published" }, { app: "mail", state: "removed" }, { app: "forum", state: "other" }];
let look: "dark" | "auto" | "light" = "auto";
let outside = is("none") ? [] : [{ app: "psitube", via: "psitube", host: "nordhost.example", at: Date.now() - 86400000 }, { app: "ipfs", via: "ipfs", host: "kumo.example", at: Date.now() - 3 * 86400000 }];
const NAMES: Record<string, string> = { chat: "Chat", mail: "Mail", forum: "Forum", psitube: "PsiTube" };
const spendOf = (name: string): Spend => {
    const limit = approved.has(name) ? (limits[name] ?? proposed) : null;
    return { app: name, name: NAMES[name] ?? name, approved: approved.has(name), limit, spent: limit ? (used[name] ?? "0.00") : "0.00", periodEnds: limit ? Date.now() + (limit.per === 604800 ? 76 : 5) * HOUR : null, lastMinute: name === "chat" && is("rate-reached") ? 10 : 1 };
};
let waiting: Pending | null = {
    id: "p1",
    app: "chat",
    name: "Chat",
    reason: is("budget-reached") ? "budget" : is("rate-reached") ? "rate" : is("over-left") ? "over-left" : is("ask-above") ? "ask-above" : is("all-reached") ? "all" : "first",
    tx: askedTx() ?? { app: "chat", actions: [{ service: "chat", method: "post", args: '{"room":42,"sealed":"8f1c…e07a","len":42}' }], ...(is("bundled-key") ? { publishesKey: true } : {}) },
};
let held = is("low-fuel") ? 0.31 : is("draining", "limit") ? 3.2 : 8.75;
const fuelNow = (): Fuel => ({ held: held.toFixed(2), capacity: "12.00", low: held < 1 });
const listeners = new Set<(sent: Sent) => void>();
const send = (name: string, fuel: number, large = false) => {
    held = Math.max(0, held - fuel);
    for (const heard of listeners) heard({ app: name, name: NAMES[name] ?? name, fuel: fuel >= 0.01 ? fuel.toFixed(2) : fuel.toFixed(4), at: Date.now(), large });
};
/** The fuel line's scenarios: transactions by a clock, for as long as somebody listens. */
const clock = () => {
    const timers: number[] = [];
    const every = (ms: number, run: () => void) => timers.push(window.setInterval(run, ms));
    if (is("one")) every(3500, () => send("chat", 0.0021));
    if (is("burst")) every(700, () => send("forum", 0.004));
    if (is("draining")) every(600, () => send("psitube", 0.09));
    if (is("large")) {
        timers.push(window.setTimeout(() => send("psitube", 0.42, true), 400));
        every(9000, () => send("psitube", 0.42, true));
    }
    return () => timers.forEach((timer) => (window.clearInterval(timer), window.clearTimeout(timer)));
};

let account: string | null = is("signed-out") ? null : "alice";
const session = (): Session => ({ account, network: "Psinet" });

const app = (a: Partial<StoreApp> & Pick<StoreApp, "account" | "name" | "summary" | "category">): StoreApp => ({ icon: null, publisher: a.account, stars: 4.5, reviews: 120, about: "", installed: false, ...a });
// (The icons of the listings this tree has: packages/user/AppStore/icons. Chat, Mail and PsiTube have none there yet, so a letter is drawn for them.)
const LISTED = { forum: new URL("../../../../AppStore/icons/forum.svg", import.meta.url).href, ipfs: new URL("../../../../AppStore/icons/ipfs.svg", import.meta.url).href, tokens: new URL("../../../../AppStore/icons/tokens.svg", import.meta.url).href, vserver: new URL("../../../../AppStore/icons/vserver.svg", import.meta.url).href };
// (Apps that come with the network: not in the store's list, and known by their account all the same.)
const BUNDLED: StoreApp[] = [
    { account: "explorer", name: "Explorer", summary: "Blocks and transactions", category: "Tools", icon: null, publisher: "explorer", stars: 4.5, reviews: 120, about: "", installed: true },
    { account: "tokens", name: "Tokens", summary: "Balances and transfers", category: "Finance", icon: LISTED.tokens, publisher: "tokens", stars: 4.5, reviews: 120, about: "", installed: true },
    { account: "vserver", name: "Resources", summary: "Fuel and what you paid ahead", category: "Tools", icon: LISTED.vserver, publisher: "vserver", stars: 4.5, reviews: 120, about: "", installed: true },{ account: "ipfs", name: "Files", summary: "Your files, kept by the hosts you choose", category: "Productivity", icon: LISTED.ipfs, publisher: "ipfs", stars: 4.5, reviews: 120, about: "", installed: true }];
const APPS: StoreApp[] = [
    app({ account: "psitube", name: "PsiTube", summary: "Watch and publish video, kept by the hosts people choose", category: "Video", publisher: "psitube", stars: 4.3, reviews: 86, installed: is("installed"),
        about: "Channels, comments, likes and subscriptions. A video is kept by its uploader's host; you can keep a copy at yours.\n\nWatching a video kept by a host outside Psinet asks you first." }),
    app({ account: "chat", name: "Chat", summary: "Messages and calls, sealed between your devices", category: "Social", stars: 4.7, reviews: 412, installed: true }),
    app({ account: "forum", name: "Forum", summary: "Communities with topics and members", category: "Social", stars: 4.4, reviews: 203, icon: LISTED.forum }),
    app({ account: "mail", name: "Mail", summary: "Sealed mail between accounts", category: "Productivity", stars: 4.2, reviews: 57 }),
];

export const data: Data = {
    session: () => answer(session, { sure: true }),
    signIn: async () => {
        await wait(400);
        account = "alice";
        return session();
    },
    storeApp: (name) => answer(() => (is("unknown-app") ? null : ([...APPS, ...BUNDLED].find((a) => a.account === name) ?? null)), { sure: true }),
    storeApps: () => answer(() => APPS, { sure: true }),
    install: async (name) => {
        await act("The app was not installed: the network did not answer.");
        const found = APPS.find((a) => a.account === name);
        if (found) found.installed = true;
    },
    grants: () => answer(() => grants, { sure: true }),
    setGrant: async (kind, name, on) => {
        await wait(120);
        grants = { ...grants, [kind]: grants[kind].map((row) => (row.app === name ? { ...row, on } : row)) };
    },
    removeHost: async (name, domain) => {
        await wait(120);
        grants = { ...grants, hosts: grants.hosts.filter((row) => row.app !== name || row.domain !== domain) };
    },
    publishedKeys: () => answer(() => keyRows.map((row) => ({ ...row })), { sure: true }),
    removeKey: async (name) => {
        await act("The key was not removed: the network did not answer.");
        keyRows = keyRows.map((row) => (row.app === name ? { ...row, state: "removed" as const } : row));
    },
    publishAgain: async (name) => {
        await wait(150);
        keyRows = keyRows.filter((row) => row.app !== name);
    },
    fuel: () => Promise.resolve(fuelNow()),
    spend: (name) => answer(() => spendOf(name), { sure: true }),
    spends: () => answer(() => ["chat", "mail", "forum", "psitube"].filter((name) => approved.has(name)).map(spendOf), { sure: true }),
    setSpend: async (name, limit) => {
        await wait(150);
        approved.add(name);
        if (limit) limits[name] = limit;
        else delete limits[name];
    },
    spendAll: () => answer(() => ({ limit: { ...all }, spent: is("all-reached") ? "5.00" : is("none") ? "0.00" : "1.43", periodEnds: is("none") ? null : Date.now() + 5 * HOUR, askAbove }), { sure: true }),
    setSpendAll: async (limit, above) => {
        await wait(150);
        all = limit;
        askAbove = above;
    },
    spendDefault: () => answer(() => ({ ...proposed }), { sure: true }),
    setSpendDefault: async (limit) => {
        await wait(150);
        proposed = limit;
    },
    estimate: () => answer(() => ({ fuel: is("estimate-unavailable") ? null : is("estimate-high") ? "0.21" : is("over-left") ? "0.08" : is("ask-above") ? "0.12" : is("bundled-key") ? "0.0034" : "0.0021" }), { sure: true }),
    pending: () => answer(() => waiting, { sure: true }),
    answer: async (_id, how) => {
        await wait(200);
        waiting = null;
        if (how !== "refuse") send("chat", 0.0021);
    },
    ...activityData,
    appearance: () => answer(() => look, { sure: true }),
    setAppearance: async (next) => {
        await wait(80);
        look = next;
    },
    kept: () => answer(() => !is("not-kept"), { sure: true }),
    forgetPlaces: () => wait(80),
    limitsEnforced: () => answer(() => true, { sure: true }),
    outsideList: () => answer(() => outside, { sure: true }),
    outsideRemove: async (line) => {
        await wait(120);
        outside = outside.filter((one) => one.app !== line.app || one.via !== line.via || one.host !== line.host);
    },
    onTransaction: (heard) => {
        listeners.add(heard);
        const stop = clock();
        return () => (listeners.delete(heard), stop());
    },
    relays: () => answer(() => ({ relays: { ...relays, servers: relays.servers.map((s) => ({ ...s })) }, host: host(), synced: !is("not-kept") }), { sure: true }),
    setRelays: async (next) => {
        await wait(120);
        relays = next;
    },
    addRelay: async (typed) => {
        await wait(150);
        const url = typed.url.trim().toLowerCase();
        if (!/^(stun|turns?):[a-z0-9.-]+(:[0-9]{1,5})?(\?transport=(udp|tcp))?$/.test(url)) return { ok: false, why: url ? "The address must start with stun:, turn: or turns:." : "Type a server's address, such as turn:relay.example.com:3478." };
        if (relays.servers.some((s) => s.url === url)) return { ok: false, why: "That server is in your list already." };
        if (!url.startsWith("stun:") && (!typed.username.trim() || !typed.credential)) return { ok: false, why: "A relay (turn:) needs the username and the password its operator gave you." };
        relays = { ...relays, servers: [...relays.servers, { url, username: typed.username.trim(), credential: typed.credential, on: true }] };
        return { ok: true };
    },
    tests: () => answer(() => (is("tested") ? { ...TESTS } : {}), { sure: true }),
    testRelay: async (url) => {
        await wait(is("slow") ? 2500 : 600);
        return TESTS[url] ?? { ok: false, words: "No answer in time: check the address and the port." };
    },
};
