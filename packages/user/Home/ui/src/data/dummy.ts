// THE DUMMY DATA LAYER: made-up servers, addresses, apps and reviews. Scenarios: typical · tested (every server
// has been tested: two answered, one did not) · relay-only · host-no-relay (the host offers no relay) · none (no
// host and no server of the person's own) · installed (the app of the link is installed already: after Install) ·
// unknown-app (the store has no such app) · signed-out · slow · error.
import { act, answer, is, wait } from "../../../../../shared-ui/lib/dummy";

import type { Connections, Data, RelayServer, Session, StoreApp, TestResult } from "./api";

const HOST = "Psiber";
const servers: RelayServer[] = is("none")
    ? []
    : [
          { id: "h-stun", kind: "stun", address: "stun.psiber.psinet.example:3478", source: "host", hostName: HOST, on: true, hasLogin: false, price: "" },
          ...(is("host-no-relay") ? [] : [{ id: "h-turn", kind: "turn", address: "turn.psiber.psinet.example:3478", source: "host", hostName: HOST, on: true, hasLogin: false, price: "0.05 PSI per GB passed" } as RelayServer]),
          { id: "m-1", kind: "stun", address: "stun.home.example:3478", source: "mine", hostName: "", on: true, hasLogin: false, price: "" },
          { id: "m-2", kind: "turn", address: "turn.home.example:5349", source: "mine", hostName: "", on: false, hasLogin: true, price: "" },
      ];
let relayOnly = is("relay-only");
const connections = (): Connections => ({ servers: servers.map((s) => ({ ...s })), relayOnly, host: is("none") ? null : { name: HOST, domain: "psiber.psinet.example", offersRelay: !is("host-no-relay") } });

const TESTS: Record<string, TestResult> = {
    "h-stun": { ok: true, ms: 19, sawAddress: "203.0.113.7", words: "" },
    "h-turn": { ok: true, ms: 24, sawAddress: "203.0.113.7", words: "" },
    "m-1": { ok: true, ms: 41, sawAddress: "203.0.113.7", words: "" },
    "m-2": { ok: false, ms: null, sawAddress: null, words: "It did not accept the name and password." },
};

let account: string | null = is("signed-out") ? null : "alice";
const session = (): Session => ({ account, network: "Psinet" });

const app = (a: Partial<StoreApp> & Pick<StoreApp, "account" | "name" | "summary" | "category">): StoreApp => ({ icon: null, publisher: a.account, stars: 4.5, reviews: 120, about: "", installed: false, ...a });
const APPS: StoreApp[] = [
    app({ account: "psitube", name: "PsiTube", summary: "Watch and publish video, kept by the hosts people choose", category: "Video", publisher: "psitube", stars: 4.3, reviews: 86, installed: is("installed"),
        about: "Channels, comments, likes and subscriptions. A video is kept by its uploader's host; you can keep a copy at yours.\n\nWatching a video kept by a host outside Psinet asks you first." }),
    app({ account: "chat", name: "Chat", summary: "Messages and calls, sealed between your devices", category: "Social", stars: 4.7, reviews: 412, installed: true }),
    app({ account: "forum", name: "Forum", summary: "Communities with topics and members", category: "Social", stars: 4.4, reviews: 203 }),
    app({ account: "mail", name: "Mail", summary: "Sealed mail between accounts", category: "Productivity", stars: 4.2, reviews: 57 }),
];

export const data: Data = {
    session: () => answer(session, { sure: true }),
    signIn: async () => {
        await wait(400);
        account = "alice";
        return session();
    },
    storeApp: (name) => answer(() => (is("unknown-app") ? null : (APPS.find((a) => a.account === name) ?? null)), { sure: true }),
    storeApps: () => answer(() => APPS, { sure: true }),
    install: async (name) => {
        await act("The app was not installed: the network did not answer.");
        const found = APPS.find((a) => a.account === name);
        if (found) found.installed = true;
    },
    connections: () => answer(connections),
    saveConnections: async (next) => {
        await wait(120);
        servers.sort((a, b) => next.order.indexOf(a.id) - next.order.indexOf(b.id));
        for (const server of servers) server.on = next.on[server.id] ?? server.on;
        relayOnly = next.relayOnly;
    },
    addServer: async (server) => {
        await wait(200);
        const added: RelayServer = { id: `m-${Date.now()}`, kind: server.kind, address: server.address, source: "mine", hostName: "", on: true, hasLogin: !!server.username, price: "" };
        servers.push(added);
        return added;
    },
    removeServer: async (id) => {
        await wait(100);
        servers.splice(servers.findIndex((s) => s.id === id), 1);
    },
    tests: () => answer(() => (is("tested") ? { ...TESTS } : {}), { sure: true }),
    testServer: async (id) => {
        await wait(is("slow") ? 2500 : 600);
        return TESTS[id] ?? { ok: false, ms: null, sawAddress: null, words: "It did not answer in 5 seconds." };
    },
};
