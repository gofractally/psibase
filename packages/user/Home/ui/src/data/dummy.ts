// THE DUMMY DATA LAYER: made-up servers, addresses, apps and reviews. Scenarios: typical (the host relays; two
// servers of the person's own, one off) · tested (both were tested: one answered, one refused the password) ·
// relay-only · host-no-relay (no host of the list offers a relay) · host-refused (the host stopped its relay: more
// is used there than is paid ahead plus what it lets run up) · host-down · none (no server of the person's own) ·
// not-kept (the list could not be written to the account's files) · installed (the app of the link is one of the
// person's already) · unknown-app (the store has no such app) · signed-out · slow · error.
import { act, answer, is, wait } from "../../../../../shared-ui/lib/dummy";

import type { Data, HostRelay, Relays, Session, StoreApp, TestVerdict } from "./api";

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
