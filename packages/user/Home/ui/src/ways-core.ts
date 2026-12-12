// WAYS TO USE THE NETWORK: what the page `/ways.html` says (ways.ts draws it).
//
// Three ways in: the web, the installed web app, and the app (psibrowser, `rust/node/psibrowser`), which runs in
// one of two modes. Every line here is a claim about what a person gets and whose word they take, so each is held
// to what is built: the first two to this dock (README, "Installed as an app"), the app's to
// `rust/node/psibrowser/README.md` and `LIGHT.md`. A line that stops being true is changed here and nowhere else;
// the test beside this file holds the ones that must never be softened.
//
// This file draws nothing and reads nothing of the browser.

/** One of the ways, or one of the app's two modes. */
export type WayId = "web" | "installed" | "light" | "full";

/** A way as a card says it. */
export interface Way {
    id: WayId;
    title: string;
    /** One line: what it is. */
    what: string;
    /** What it is good for. */
    goodFor: string;
    /** What a person gets. */
    gets: readonly string[];
    /** What it costs, and whose word is taken. */
    costs: readonly string[];
}

export const titleOf = (network: string) => `Ways to use ${network}`;

export const LEAD = "Three ways in, and the same network behind each. They differ in what you install, in what is kept for you, and in whose word you take for what you see.";

export const WAYS: readonly Way[] = [
    {
        id: "web",
        title: "Web",
        what: "In a tab of your browser.",
        goodFor: "Demos and short visits.",
        gets: ["Nothing to install: open the address."],
        costs: [
            "What the browser keeps for you may be lost when the browser clears its cache.",
            "You trust the provider for everything: the pages, their code and every answer come from the node you are connected to.",
        ],
    },
    {
        id: "installed",
        title: "Installed web app",
        what: "The same pages, in a window of their own (a PWA).",
        goodFor: "Everyday use on a phone or a computer.",
        gets: ["A window of its own: apps stay inside it.", "Faster starts: the shell is kept on the device.", "What it keeps is protected from the browser's automatic clean-up, when the browser grants that."],
        costs: ["You still trust the provider for everything, and the service worker it sent."],
    },
    {
        id: "light",
        title: "Light",
        what: "No node. It follows the network by its producers' signatures.",
        goodFor: "Everyday use on a computer, when you will not take a provider's word for the code you run.",
        gets: [
            "Pages, scripts and plugins are checked against what the network published before they are shown, with no service worker.",
            "What it keeps is in a folder of its own on your disk, not in a browser's cache.",
            "Passkeys of its own, in the system's keychain.",
            "Low bandwidth: signatures and the files you open, not every block.",
        ],
        costs: ["Queries are still answered by a provider, on its word.", "Only an app published in the network's file store can be checked. Others are not shown unless you ask for them unchecked."],
    },
    {
        id: "full",
        title: "Full",
        what: "A node of your own, with a window.",
        goodFor: "Privacy, fast queries and the most responsive apps.",
        gets: ["Private: it asks nobody. Every page and every answer comes from its own copy of the network.", "Fast queries: they are answered on your machine."],
        costs: ["It needs the bandwidth and the disk to keep up with every change of the network's state.", "A transaction you send still goes to the network."],
    },
];

export const way = (id: WayId): Way => WAYS.find((w) => w.id === id)!;

/** The app: one card, with its two modes inside. */
export const APP = {
    title: "App",
    what: "psibrowser: a program on your computer, in one of two modes.",
    /** THE BUTTON SAYS WHAT IS TRUE: there is no download. */
    action: "Build from source",
    /** Where the source is, in the network's repository. */
    path: "rust/node/psibrowser",
    build: "cargo build --release",
    run: { light: "psibrowser --mode light --chain <the network's chain id> --peer http://<a node>", full: "psibrowser --mode full --peer <a node>" },
    note: "There is no download yet. It has been built and run on a Mac only.",
} as const;

/** The table: one row for each thing that differs, a cell for each way in the order of `COLUMNS`. */
export const COLUMNS: readonly WayId[] = ["web", "installed", "light", "full"];
export const COLUMN_NAMES: Readonly<Record<WayId, string>> = { web: "Web", installed: "Installed web app", light: "App, light", full: "App, full" };

export interface Row {
    what: string;
    cells: Readonly<Record<WayId, string>>;
}

export const COMPARE: readonly Row[] = [
    {
        what: "Pages and their code",
        cells: { web: "From the provider, unchecked", installed: "From the provider, unchecked; kept by its service worker", light: "From a provider, each file checked against the network", full: "From your own node" },
    },
    { what: "Answers to queries", cells: { web: "The provider's word", installed: "The provider's word", light: "The provider's word", full: "Your own node's" } },
    { what: "Who learns what you look at", cells: { web: "The provider", installed: "The provider", light: "The provider", full: "Nobody" } },
    {
        what: "What is kept, and where",
        cells: { web: "In the browser; may be cleared", installed: "In the browser; protected from automatic clean-up when granted", light: "In a folder on your disk", full: "In a folder on your disk, with the network's whole state" },
    },
    { what: "Passkeys", cells: { web: "The browser's", installed: "The browser's", light: "The program's own, in the system's keychain", full: "The program's own, in the system's keychain" } },
    { what: "Bandwidth and disk", cells: { web: "What you open", installed: "What you open", light: "What you open, and the producers' signatures", full: "Every change of the network's state" } },
    { what: "To install", cells: { web: "Nothing", installed: "Add it from the browser", light: "Build from source", full: "Build from source" } },
];

/** What the page can tell about how it is being used. It never guesses: `undefined` says nothing. */
export interface Seen {
    /** The browser says the page runs as an installed app (its display mode, or an iPhone's `navigator.standalone`). */
    standalone: boolean;
    /** What this page's own reply said in the header `Psibase-Light` (psibrowser's light mode marks every reply). */
    light: string | null;
}

/**
 * Which way this page is being used, where that is known. A tab of a browser and the window of the app in full
 * mode look the same to a page, so neither is ever claimed.
 */
export const usingNow = (seen: Seen): WayId | undefined => {
    if (seen.light === "verified" || seen.light === "unverified") return "light";
    if (seen.standalone) return "installed";
    return undefined;
};

/** Light mode, and this very page was passed on unchecked (the dock is not yet in the network's file store). */
export const uncheckedHere = (seen: Seen) => seen.light === "unverified";
export const UNCHECKED_NOTE = "This page itself was not checked: Home is not yet published in the network's file store, so it was shown on the provider's word.";

/** The network's host, from the dock's (`home.<network>`), without the port. */
export const networkOf = (hostname: string) => {
    const at = hostname.indexOf(".");
    return at < 0 ? hostname : hostname.slice(at + 1);
};
