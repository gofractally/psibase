// THE DUMMY DATA LAYER: made-up hosts, prices, reviews, counts and speeds. Scenarios (the stand-in's panel, or
// `?scenario=` in the address): typical · measured (speeds already taken) · empty (no host registered, no list) ·
// full (the list holds its 5) · slow · error.
import { act, answer, is, wait } from "@shared/lib/dummy";
import { askHomeToAllow } from "@shared/lib/dummy-dock";

import type { Data, Host, MyHosts, Ping, Review } from "./api";

const host = (h: Partial<Host> & Pick<Host, "account" | "domain">): Host => ({
    name: "", inNetwork: false, verified: true, picture: null, pitch: "", countries: [], storagePrice: "0.50", transferPrice: "0.02", relayPrice: "",
    freeFirst: "2", offers: ["files"], stars: 0, reviews: 0, starCounts: [0, 0, 0, 0, 0], firstChoiceOf: 0, listedBy: 0, producer: false, points: [], about: "",
    key: "02a1 9f3c … 77e0", ...h,
});

const HOSTS: Host[] = [
    host({ account: "psiber", name: "Psiber", domain: "psiber.psinet.example", inNetwork: true, pitch: "Fast nodes in Frankfurt and Amsterdam", countries: ["DE", "NL"],
        storagePrice: "0.80", relayPrice: "0.05", offers: ["files", "mailbox", "relay"], stars: 4.6, reviews: 212, starCounts: [131, 51, 17, 9, 4], firstChoiceOf: 1840, listedBy: 3120, producer: true,
        points: ["Daily copies kept in a second country", "No request logs kept past a day", "Answers support mail within a day"],
        about: "We have run nodes for Psinet since its first month. Two sites, our own machines, power from the grid's renewable share.\n\nAsk us anything at hello@psiber.example." }),
    host({ account: "tessera", name: "Tessera", domain: "tessera.psinet.example", inNetwork: true, pitch: "A co-operative of eleven members", countries: ["DE"],
        storagePrice: "0.70", relayPrice: "0.04", offers: ["files", "relay"], stars: 4.4, reviews: 97, starCounts: [58, 25, 9, 3, 2], firstChoiceOf: 610, listedBy: 1405,
        points: ["Owned by its members", "Prices set by a yearly vote"], about: "Tessera is owned by the people who use it." }),
    host({ account: "nordhost", name: "Nordhost", domain: "nordhost.example", pitch: "Cold, cheap and far north", countries: ["IS"],
        storagePrice: "0.55", offers: ["files"], stars: 4.1, reviews: 38, starCounts: [19, 10, 5, 3, 1], firstChoiceOf: 122, listedBy: 560,
        points: ["Geothermal power", "Largest files welcome"], about: "Storage in Iceland." }),
    host({ account: "kumo", name: "Kumo", domain: "kumo.example", pitch: "Tokyo and Osaka", countries: ["JP"],
        storagePrice: "0.40", relayPrice: "0.06", offers: ["files", "mailbox", "relay"], stars: 3.9, reviews: 21, starCounts: [9, 6, 3, 2, 1], firstChoiceOf: 80, listedBy: 240,
        points: ["Lowest price listed"], about: "Hosting in Japan." }),
    host({ account: "attic", domain: "attic.example", verified: false, countries: ["US", "BR"], storagePrice: "0.10", listedBy: 3 }),
];

const REVIEWS: Review[] = [
    { account: "mira", name: "Mira K.", stars: 5, when: "2 days ago", text: "Moved 40 GB of family video here from my laptop. The copy checked itself and it has been there since." },
    { account: "oto", name: "oto", stars: 4, when: "last week", text: "Down once for an hour in March, said so on their page before I noticed." },
    { account: "lev", name: "Lev", stars: 2, when: "3 weeks ago", text: "Slow from where I am (310 ms). Fine otherwise." },
];

// What the person did since the page opened (the dummy's memory; gone on reload).
const mine: MyHosts = is("empty")
    ? { list: [], thisDeviceOnly: [] }
    : is("full")
      ? { list: ["psiber", "nordhost", "kumo", "harbor", "attic"], thisDeviceOnly: [] }
      : { list: ["psiber", "nordhost"], thisDeviceOnly: ["attic"] };
const taken = new Map<string, Ping>(is("measured") ? [["psiber", { account: "psiber", ms: 18, at: Date.now() - 180000 }], ["tessera", { account: "tessera", ms: 22, at: Date.now() - 180000 }], ["nordhost", { account: "nordhost", ms: 64, at: Date.now() - 86400000 }]] : []);
const allowed = new Set<string>(["nordhost.example"]);
const SPEED: Record<string, number | null> = { psiber: 18, tessera: 22, nordhost: 64, kumo: 212, attic: null };
// (`full` needs five real hosts: one more that is only ever in that list.)
const all = (): Host[] => (is("full") ? [...HOSTS, host({ account: "harbor", name: "Harbor", domain: "harbor.psinet.example", inNetwork: true, pitch: "Lisbon", countries: ["PT"], storagePrice: "0.75", offers: ["files"], stars: 4.0, reviews: 12, starCounts: [5, 4, 2, 1, 0], firstChoiceOf: 40, listedBy: 96 })] : HOSTS);

export const data: Data = {
    hosts: ({ sort, country }) =>
        answer(() => {
            if (is("empty")) return [];
            const by: Record<typeof sort, (a: Host, b: Host) => number> = {
                "first-choice": (a, b) => b.firstChoiceOf - a.firstChoiceOf,
                listed: (a, b) => b.listedBy - a.listedBy,
                rating: (a, b) => b.stars - a.stars,
                price: (a, b) => Number(a.storagePrice) - Number(b.storagePrice),
                speed: (a, b) => (taken.get(a.account)?.ms ?? 1e9) - (taken.get(b.account)?.ms ?? 1e9),
            };
            return all().filter((h) => !country || h.countries.includes(country)).sort(by[sort]);
        }),
    host: (account) => answer(() => all().find((h) => h.account === account) ?? null),
    reviews: (account) => answer(() => (all().find((h) => h.account === account)?.reviews ? REVIEWS : [])),
    totals: () => answer(() => ({ hosts: is("empty") ? 0 : all().length, producers: 13, producersThatHost: is("empty") ? 0 : 9 }), { sure: true }),
    myHosts: () => answer(() => ({ list: [...mine.list], thisDeviceOnly: [...mine.thisDeviceOnly] })),
    setMyHosts: async (list) => {
        await act("Your list was not changed: the network did not answer.");
        mine.list = [...list];
        mine.thisDeviceOnly = mine.thisDeviceOnly.filter((a) => !list.includes(a));
    },
    setThisDeviceOnly: async (account, kept) => {
        await wait(60);
        mine.thisDeviceOnly = mine.thisDeviceOnly.filter((a) => a !== account).concat(kept ? [account] : []);
    },
    ping: async (account) => {
        await wait(is("slow") ? 2500 : 300 + Math.random() * 500);
        const base = SPEED[account] ?? null;
        const ping: Ping = { account, ms: base === null ? null : base + Math.round(Math.random() * 6), at: Date.now() };
        taken.set(account, ping);
        return ping;
    },
    pings: () => answer(() => [...taken.values()], { sure: true }),
    allowed: (domain) => answer(() => allowed.has(domain), { sure: true }),
    askHomeToAllow: async (domain) => {
        const yes = await askHomeToAllow(domain);
        if (yes) allowed.add(domain);
        return yes;
    },
    postReview: () => act("Your review was not posted: the network did not answer."),
};
