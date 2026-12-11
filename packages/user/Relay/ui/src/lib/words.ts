// THE RELAY PAGE'S WORDS, in one table. The other side is a NETWORK
// everywhere. Few words: a heading, one short line at most under it, and
// what takes explaining behind an (i).
import type { Found, Network, Since } from "./relay";

export const TITLE = "Networks";
export const LEAD = "The networks this one can reach.";
export const ADD_BUTTON = "Add a network";
export const EMPTY_TITLE = "No networks yet";
export const EMPTY_LINE = "Add the first one: all it takes is its address.";
export const COULD_NOT_READ = "The networks could not be read. Try again.";
export const DETAILS = "Details";
export const BACK = "Networks";
export const NOT_FOUND = "There is no such network here.";

export const UNNAMED = "Unnamed network";
/** What a network is called: its profile's name where that is read; else the name it proved here; else the address this device has for it. */
export const nameOf = (network: Pick<Network, "name" | "address"> & { displayName?: string }) => network.displayName || network.name || network.address || UNNAMED;
/** What a network's own page is addressed by: its name where it is the only one of that name, else its id. */
export const keyOf = (network: Pick<Network, "name" | "sameName" | "chain">) => (network.name && !network.sameName ? network.name : network.chain);
export const find = (networks: Network[], key: string) => networks.find((n) => keyOf(n) === key) ?? networks.find((n) => n.chain === key);

/** THE MARK of a network until it has a proven picture: its first letter on a colour made from its id, the same everywhere. */
export const markOf = (network: Pick<Network, "name" | "address">) => (network.name || network.address || "?").slice(0, 1).toUpperCase();
export const HUES = ["bg-sky-600", "bg-emerald-600", "bg-violet-600", "bg-amber-600", "bg-rose-600", "bg-teal-600", "bg-indigo-600", "bg-fuchsia-600"] as const;
export const hueOf = (chain: string) => HUES[(parseInt(chain.slice(0, 6) || "0", 16) || 0) % HUES.length];

/** The badge: one word, and its colour. Waiting is said only when relay says the connection is not usable. */
export type Badge = { text: string; tone: "good" | "wait" };
export const badgeOf = (network: Pick<Network, "usable">): Badge => (network.usable ? { text: "Connected", tone: "good" } : { text: "Not in use", tone: "wait" });
export const NOT_READY_LINE = "This connection is not in use.";

export const SECURED = { many: "Secured by its block producers", one: "Secured by any one of its block producers" } as const;
export const securedOf = (network: Pick<Network, "anyOneProducer">) => (network.anyOneProducer ? SECURED.one : SECURED.many);
export const SECURED_HELP = {
    many: "What this network accepts from it is signed by a large share of its block producers.",
    one: "What this network accepts from it rests on the word of any one of its block producers. Treat it as you would that one operator.",
} as const;
export const securedHelp = (network: Pick<Network, "anyOneProducer">) => (network.anyOneProducer ? SECURED_HELP.one : SECURED_HELP.many);
export const SAME_NAME = "Another network here calls itself the same. Check the address.";

/** How long ago, in one unit. */
export const ago = (then: number, now: number) => {
    const s = Math.max(0, now - then);
    if (s < 90) return "just now";
    if (s < 5400) return `${Math.round(s / 60)} minutes ago`;
    if (s < 129600) return `${Math.round(s / 3600)} hours ago`;
    return `${Math.round(s / 86400)} days ago`;
};
export const LABELS = { secured: "Security", heard: "Last heard from", connected: "Connected", address: "Address" } as const;
export const heardOf = (network: Pick<Network, "lastHeard">, now: number) => (network.lastHeard ? ago(network.lastHeard, now) : "not yet");
const day = (seconds: number) => new Date(seconds * 1000).toISOString().slice(0, 10);
export const sinceOf = (since: Since | null) => (!since || (!since.time && !since.by) ? "" : [since.time ? day(since.time) : "", since.by ? `by @${since.by}` : ""].filter(Boolean).join(" "));
export const NO_ADDRESS = "not known on this device";
/** A network's own page: what its profile says beyond the card. Its own words. */
export const ABOUT = "About";
export const LINKS = "Links";
/** Where a card has no icon: what showing it takes, said on a press. */
export const SHOW_ICON = "Show this network's icon";
export const iconNeeds = (address: string) =>
    address
        ? `Your device would ask ipfs.${address} for it, and that host is not on your list of outside hosts for Networks. A page cannot add it for you yet.`
        : "This device has no address for this network, so it cannot ask it for its icon.";

// ---- adding a network ----

export const ADD_TITLE = "Add a network";
export const ADDRESS_LABEL = "Its address";
export const ADDRESS_PLACEHOLDER = "example.org";
export const LOOK_UP = "Look up";
export const LOOKING = "Looking…";
export const NOT_AN_ADDRESS = "That is not an address. Try a name such as example.org.";
export const OWN_ADDRESS = "That is this network's own address.";
export const notFoundAt = (address: string) => `No network answered at ${address}. Check the address.`;
export const opening = (address: string) => `A window of ${address} opens for a moment.`;
export const openInBar = (address: string) => `Press “Open” in the bar at the top to ask ${address}.`;
export const BLOCKED = "Your browser blocked the window. Allow pop-ups for this page, then press again.";
export const closedEarly = (address: string) => `${address}'s window was closed before it answered. Press again.`;
export const FOUND_TITLE = "Is this the one?";
export const FOUND_HELP = "Anyone can run a network with a name close to one you know: go by the address. Connecting moves nothing of yours; you sign once.";
export const foundName = (found: Pick<Found, "name" | "address">) => found.name || found.address;
export const ALREADY = "Already connected.";
export const ITSELF = "That is this network itself.";
export const CONNECT = "Connect";
export const CONNECTING = "Connecting…";
export const SIGN_IN = "Sign in";
export const SIGN_IN_TO_ADD = "to add a network: an account connects it.";
export const askedAs = (asked: string, open: string) => `This was asked for as @${asked}. Networks is open as @${open} here.`;
export const openAs = (account: string) => `Open Networks as @${account}`;
export const connectedNow = (name: string) => `${name} is connected.`;
export const connectedNotReady = (name: string) => `${name} is added. ${NOT_READY_LINE}`;
/** Why the person is here, where another app sent them (the owner's sentence, said by the page that can act on it). */
export const askedBy = (app: string) => `No relay exists to this network yet. ${app} asked to create one.`;
export const backTo = (app: string) => `Back to ${app}`;
/** After Connect: the network's profile kept on this network, in one press. */
export const keepProfile = (name: string) => `Keep ${name}'s profile here`;
export const KEEP_LINE = "Uses a little of your storage. Then everyone on this network sees its name, description and icon.";
export const KEEPING = "Keeping…";
export const KEPT = "Its profile is kept here.";
export const cannotKeep = (address: string) => `Its profile could not be fetched: ipfs.${address} is not on your list of outside hosts for Networks, and a page cannot add it for you yet.`;
/** A connection is one way: the same visit offers the other, for a person with an account there. */
export const connectThere = (name: string) => `Connect this network on ${name} too`;
export const CONNECTING_THERE = "Waiting for its window…";
export const bothWays = (name: string) => `${name} is connected, both ways.`;
/** For a person with no account there: one line, and the way for somebody who has one. */
export const otherWay = (name: string) => `No account on ${name}? Until it connects this network, nothing arrives there.`;
export const otherWayLink = (address: string) => `Open ${address}`;
export const SEE_ALL = "See all networks";
export const APP_NAMES: Record<string, string> = { bridge: "Token Bridge", tokens: "Wallet" };
export const appName = (app: string) => APP_NAMES[app] ?? app;
/** A refusal as the plugin said it, without its kind. */
export const plain = (error: unknown) => String((error as Error)?.message ?? error ?? "").replace(/^[a-z-]+: /, "") || "That did not work. Try again.";
