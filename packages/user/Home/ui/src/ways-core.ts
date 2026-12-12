// WAYS TO USE THE NETWORK: what the page `/ways.html` says (ways.ts draws it), and what the dock's sheet "Improve
// your experience" says of the same ways (pwa.ts draws it).
//
// Three ways in: the web, the installed app (a PWA), and the desktop app (psibrowser, `rust/node/psibrowser`), which
// is ONE program with three modes: Light, Full State and Full Validator. Every line here is a claim about what a
// person gets and whose word they take, so each is held to what is built: the first two to this dock (README,
// "Installed as an app"), the desktop app's to `rust/node/psibrowser/README.md` and `LIGHT.md`. FULL STATE IS NOT
// BUILT INTO THE APP: it is named, marked so wherever it is said (`NOT_BUILT`), and nothing is claimed of it as done.
// A line that stops being true is changed here and nowhere else; the test beside this file holds the ones that must
// never be softened.
//
// This file draws nothing and reads nothing of the browser.
import { type Level, LEVEL_NAMES } from "./pwa-core";

/** The two ways that are pages in a browser: cards of their own. */
export type WayId = "web" | "installed";
/** The desktop app's modes. `light` and `full` are also levels a device can be at (pwa-core.ts); `state` is not built. */
export type ModeId = "light" | "state" | "full";

/** What a card says of a way, or of a mode the desktop app has. */
export interface Claims {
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

export const LEAD =
    "Three ways in, and the same network behind each: the web, the installed app, and the desktop app in one of its modes. They differ in what you install, in what is kept for you, and in whose word you take for what you see.";

/** A way as its card says it. */
export interface Way extends Claims {
    title: string;
}

export const WAYS: Readonly<Record<WayId, Way>> = {
    web: {
        title: "Web",
        what: "In a tab of your browser.",
        goodFor: "Demos and short visits.",
        gets: ["Nothing to install: open the address."],
        costs: [
            "What the browser keeps for you may be lost when the browser clears its cache.",
            "You trust the provider for everything: the pages, their code and every answer come from the node you are connected to.",
        ],
    },
    installed: {
        title: "Installed app (PWA)",
        what: "The same pages, kept on your device so they remember you.",
        goodFor: "Everyday use on a phone or a computer: your settings and what the apps keep stay put.",
        gets: [
            "It remembers your settings: what is kept on the device for you is protected from the browser's automatic clean-up, when the browser grants that.",
            "More can be kept on the device: storage the browser will not take back to make room, when the browser grants that.",
            "It opens with no network: the app itself is kept on the device. Today the apps inside it still need the network.",
            "Faster starts, and a window of its own: apps stay inside it.",
        ],
        costs: ["You still trust the provider for everything, and the service worker it sent."],
    },
};

export const way = (id: WayId): Way => WAYS[id];

/**
 * THE SHEET'S WORDS FOR THE SAME TWO WAYS (pwa.ts). Where the person is, and the installed app's first three gains
 * in a line each, in the card's order: what it remembers, what it keeps, and offline AS IT IS BUILT (the shell opens;
 * the apps inside do not work without the network).
 */
export const HERE_WEB = "You are here: Web, a browser tab. It works, but what the browser keeps for you may be cleared, and you take the provider's word for everything.";
export const INSTALLED_GAINS: readonly string[] = [
    "Remembers your settings",
    "More kept on this device, safe from the browser's clean-up where the browser grants that",
    "Opens with no network (the apps inside still need it today)",
];
/** Where the person is, at a level: the sheet's first line. */
export const hereOf = (level: Level) => (level === "web" ? HERE_WEB : `You are here: ${LEVEL_NAMES[level]}.`);

/** A mode of the desktop app. */
export interface Mode {
    id: ModeId;
    title: string;
    /** The mode in two or three sentences: the sheet's line, and the first of its part of the page. */
    brief: string;
    /** WHAT THE PROGRAM DOES IN THIS MODE TODAY, and how it is started. A mode it does not have has none: nothing is claimed of it. */
    built?: Claims & { run: string };
}

/** Said beside a mode the program does not have, wherever the mode is named. */
export const NOT_BUILT = "Not built into the app yet.";

export const MODES: readonly Mode[] = [
    {
        id: "light",
        title: "Light",
        brief: "Pages and scripts are checked against the network before they are shown. No node, low bandwidth. Queries are still a provider's word.",
        built: {
        what: "No node. It follows the network by its producers' signatures.",
        goodFor: "Everyday use on a computer, when you will not take a provider's word for the code you run.",
        gets: [
            "Pages, scripts and plugins are checked against what the network published before they are shown, with no service worker.",
            "What it keeps is in a folder of its own on your disk, not in a browser's cache.",
            "Passkeys of its own, in the system's keychain.",
            "Low bandwidth: signatures and the files you open, not every block.",
        ],
        costs: ["Queries are still answered by a provider, on its word.", "Only an app published in the network's file store can be checked. Others are not shown unless you ask for them unchecked."],
        run: "psibrowser --mode light --chain <the network's chain id> --peer http://<a node>",
        },
    },
    {
        id: "state",
        title: "Full State",
        // (What it is FOR, in the future tense: nothing of it runs today.)
        brief: "It will keep the network's whole state by following its changes, without running the transactions itself. Private and fast: queries will be answered on your machine. It will need the bandwidth and disk to keep up.",
    },
    {
        id: "full",
        title: "Full Validator",
        brief: "Runs every transaction itself (the services' wasms) and takes nobody's word for the state. The most work for your machine.",
        built: {
        what: "A node of your own, with a window: it runs every transaction itself.",
        goodFor: "Privacy, fast queries and the most responsive apps.",
        gets: ["Private: it asks nobody. Every page and every answer comes from its own copy of the network.", "Fast queries: they are answered on your machine."],
        costs: ["It needs the bandwidth and the disk to keep up with every change of the network's state, and the most work of the three from your machine."],
        run: "psibrowser --mode full --peer <a node>",
        },
    },
];

export const mode = (id: ModeId): Mode => MODES.find((m) => m.id === id)!;

/** The desktop app: one card, with its three modes inside. */
export const APP = {
    title: "Desktop app",
    /** (The mode is a setting of the one program. As built, it is given when the program is started: `run`, above.) */
    what: "psibrowser: one program on a computer, in one of three modes. The mode is a setting of the program (today it is chosen when the program is started), not a separate install.",
    /** The sheet's shorter line of the same. */
    brief: "One program on a computer, in one of three modes. The mode is a setting of the program, not a separate install.",
    /** THE BUTTON SAYS WHAT IS TRUE: there is no download. */
    action: "Build from source",
    /** The sheet's press, which leads to that part of the page of ways; and the line over it. */
    how: "How to build it",
    noDownload: "No download yet: it is built from source.",
    /** The sheet on a phone: no press, the card is there to be read. */
    elsewhere: { lead: "On a computer.", rest: (network: string) => `Open ${network} there for how to build it. On a phone, the installed app is the way.` },
    /** Where the source is, in the network's repository. */
    path: "rust/node/psibrowser",
    build: "cargo build --release",
    note: "There is no download yet. It has been built and run on a Mac only.",
} as const;

/** The table: one row for each thing that differs, a cell for each level a device can be at, in the order of `COLUMNS`. */
export const COLUMNS: readonly Level[] = ["web", "installed", "light", "full"];
export const COLUMN_NAMES = LEVEL_NAMES;
/** Why the table has no column for the third mode. */
export const COMPARE_NOTE = "Full State has no column: it is not built into the app yet.";

export interface Row {
    what: string;
    cells: Readonly<Record<Level, string>>;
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

/**
 * WHICH WAY THIS PAGE IS BEING USED is the dock's reading (pwa-core.ts `levelOf`: the program's user agent, the mark
 * of its light mode on a reply, the browser's display mode; with none of them, a tab of a browser). The page marks
 * that one "You are here" and the one above it as the next step.
 */
/** Light mode, and this very page was passed on unchecked (the dock is not yet in the network's file store). */
export const uncheckedHere = (seen: { light: string | null }) => seen.light === "unverified";
export const UNCHECKED_NOTE = "This page itself was not checked: Home is not yet published in the network's file store, so it was shown on the provider's word.";

/** The network's host, from the dock's (`home.<network>`), without the port. */
export const networkOf = (hostname: string) => {
    const at = hostname.indexOf(".");
    return at < 0 ? hostname : hostname.slice(at + 1);
};
