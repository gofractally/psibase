// How the page says things: addresses, sizes, kinds of file, and why
// something did not happen. Words a person sees: files, folder, site,
// upload, download, unpin, storage, refund (../../MOCK.md).
import type { NotEntered } from "@psibase/common-lib";

import { accountNumberFromString } from "@shared/lib/account-codec";

import type { Cost, Entry } from "./plugin";

export const num = (value: number | string): number => Number(value);

// ---- paths: `/a/b`; the top folder is `/` ----

export const namesOf = (path: string): string[] =>
    path.split("/").filter((part) => part !== "");

export const join = (folder: string, name: string): string =>
    `/${[...namesOf(folder), ...namesOf(name)].join("/")}`;

export const parentOf = (path: string): string =>
    `/${namesOf(path).slice(0, -1).join("/")}`;

export const nameOf = (path: string): string => namesOf(path).pop() ?? "";

/** Whether `path` is `folder` or inside it. */
export const within = (path: string, folder: string): boolean =>
    folder === "/" || path === folder || path.startsWith(`${folder}/`);

// ---- the page's addresses: `/@<account>/<path>` ----

export type Place = { account: string; path: string };

/**
 * The account and folder an address of the page names; none: the first
 * page. The account is read UNESCAPED, as each name is: it is written
 * escaped (`inAddress`).
 */
export const placeOf = (pathname: string): Place | null => {
    const match = /^\/@([^/]*)(\/.*)?$/.exec(pathname);
    if (!match) return null;
    let account: string;
    let names: string[];
    try {
        account = decodeURIComponent(match[1]);
        names = namesOf(match[2] ?? "").map(decodeURIComponent);
    } catch {
        return null;
    }
    return { account, path: `/${names.join("/")}` };
};

/**
 * A NAME AS IT IS WRITTEN INTO AN ADDRESS: of a file or a folder, or the
 * text of an account. Every byte that is not unreserved in a URL (A-Z a-z
 * 0-9 - . _ ~) is %XX. "#" begins an address's fragment, "?" its query and
 * "%" an escape: a name may have any of them, and THE TEXT OF AN ACCOUNT
 * WHOSE NAME IS HASHED BEGINS WITH "#" (gofractally/psibase#2718), which
 * written as it is makes `/@#…` the path `/@` and a fragment. The store's
 * gateway and the terminal view write the same (../../../core/src/lib.rs,
 * `in_address`); one file holds all to it (../../../vectors/address-names.json).
 */
export const inAddress = (name: string): string =>
    encodeURIComponent(name).replace(
        /[!'()*]/g,
        (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`,
    );

/**
 * Whether two texts are ONE ACCOUNT: by number, never by text. A name and
 * the "#" text of its number are two texts of one account
 * (rust/psibase_client_plugin/src/names.rs). Text that is no account's is
 * the same only as itself.
 */
export const sameAccount = (a: string, b: string): boolean => {
    if (a === b) return true;
    const number = accountNumberFromString(a);
    return number !== 0n && number === accountNumberFromString(b);
};

const encoded = (path: string) => namesOf(path).map(inAddress).join("/");

/** A folder's address in the page. */
export const folderAddress = (account: string, path: string): string =>
    path === "/"
        ? `/@${inAddress(account)}/`
        : `/@${inAddress(account)}/${encoded(path)}/`;

/** "Copy link": a file's or a folder's address by its name. */
export const linkByName = (
    origin: string,
    account: string,
    path: string,
    kind: string,
): string =>
    kind === "folder"
        ? `${origin}${folderAddress(account, path)}`
        : `${origin}/@${inAddress(account)}/${encoded(path)}`;

/** "Copy link by content": the address that names what is in it. */
export const linkByContent = (origin: string, entry: Entry): string =>
    `${origin}/ipfs/${entry.handle}`;

/** `<account>.<network>`: where an account's website is. */
export const siteOf = (
    account: string,
    location: { protocol: string; host: string },
): { name: string; url: string } => {
    const network = location.host.split(".").slice(1).join(".");
    return {
        name: `${account}.${network.replace(/:\d+$/, "")}`,
        url: `${location.protocol}//${account}.${network}/`,
    };
};

/**
 * WHAT AN ACCOUNT'S ADDRESS SHOWS, against what is kept at `site`: the
 * banner's three states (../../MOCK.md, "The banner's three states"), from
 * the two ids the plugin read apart (`Opened.site_kept`,
 * `Opened.site_shown`). "none": nothing is published, the address shows no
 * pages. "same": it shows the folder that is kept. "differs": it shows
 * what was published before, which is not what is kept now.
 */
export type SiteState = "none" | "same" | "differs";
export const siteState = (kept: string, shown: string): SiteState =>
    shown === "" ? "none" : shown === kept ? "same" : "differs";

/** The banner's line under where the files are kept: what `name` (`<account>.<network>`) shows now. */
export const siteLine = (state: SiteState, name: string, mine: boolean): string => {
    if (state === "same") return `Published: ${name} shows these files.`;
    if (state === "none")
        return mine
            ? `Nothing is published: ${name} shows no pages. Publish shows these files there. The address opens the folder's index.html.`
            : `Nothing is published: ${name} shows no pages.`;
    return mine
        ? `Not published as it is now: ${name} shows what was published before. Publish shows these files there instead.`
        : `${name} shows what was published before, not these files as they are now.`;
};
export const PUBLISH = "Publish";
export const PUBLISHING = "Publishing…";
/** The one button beside another app's question, on a page at the top of its own host. */
export const CONTINUE = "Continue";
/** In the dock the person was asked on the spot, and closed the question without an answer. */
export const notAnswered = (sentence: string) =>
    `Not published: the question “${sentence}” was not answered. Press Publish to be asked again.`;

// ---- sizes and kinds ----

export const sizeOf = (bytes: number): string => {
    if (bytes < 1024) return bytes === 1 ? "1 byte" : `${bytes} bytes`;
    const units = ["KB", "MB", "GB", "TB"];
    let value = bytes / 1024;
    let unit = 0;
    while (value >= 1024 && unit < units.length - 1) {
        value /= 1024;
        unit++;
    }
    return `${value >= 100 ? Math.round(value) : value.toFixed(1)} ${units[unit]}`;
};

const KINDS: [RegExp, string][] = [
    [/^text\/html/, "web page"],
    [/^text\/css/, "style sheet"],
    [/^text\/javascript/, "script"],
    [/^image\//, "image"],
    [/^video\//, "video"],
    [/^audio\//, "sound"],
    [/^font\//, "font"],
    [/^text\//, "text"],
    [/^application\/json/, "data"],
    [/^application\/xml/, "data"],
    [/^application\/pdf/, "document"],
    [/^application\/wasm/, "program"],
    [/^application\/zip/, "archive"],
];

/** The Type column: read from the end of the name, by the plugin. */
export const kindOf = (entry: Pick<Entry, "kind" | "content_type">): string =>
    entry.kind === "folder"
        ? "folder"
        : (KINDS.find(([type]) => type.test(entry.content_type))?.[1] ??
          "file");

// ---- names ----

const bytesOf = (text: string): number => new TextEncoder().encode(text).length;

/** Why a name cannot be given; none: it can. */
export const nameFault = (name: string): string | null => {
    if (name === "") return "Give it a name.";
    if (bytesOf(name) > 255) return "A name is at most 255 bytes long.";
    if (name === "." || name === "..") return "A name cannot be . or ..";
    // eslint-disable-next-line no-control-regex
    if (/[/\u0000-\u001f\u007f]/.test(name))
        return "A name cannot have a / in it.";
    return null;
};

/** A path has at most 16 names. */
export const MAX_DEPTH = 16;
/**
 * A folder holds as many entries as fit ONE IPFS directory node of this
 * many bytes (the profile unixfs-v1-2025; the store's `folder_bytes`). An
 * entry is a link of its name, 44 bytes, and the size of what it names
 * written in 1 to 10 bytes; the node has 4 bytes of its own.
 */
export const FOLDER_ROOM = 262144;
/** The least a link of `name` bytes is: what is counted before sending (the store counts exactly). */
export const linkBytes = (name: number): number =>
    name + 44 + (name >= 86 ? 1 : 0) + (name >= 128 ? 1 : 0);

/** Why these names cannot be added to a folder that has `there`; none: they can. */
export const roomFault = (there: string[], adding: string[]): string | null => {
    const names = new Set([...there, ...adding]);
    let sum = 4;
    for (const name of names) sum += linkBytes(bytesOf(name));
    return sum > FOLDER_ROOM
        ? "This folder would be too large: a folder holds about 4500 files. Make folders inside it."
        : null;
};

/** Why a file cannot go to `path`; none: it can. */
export const pathFault = (path: string): string | null => {
    const names = namesOf(path);
    if (names.length > MAX_DEPTH)
        return `${nameOf(path)}: it would be more than 16 folders deep.`;
    for (const name of names) {
        const fault = nameFault(name);
        if (fault) return `${name}: ${fault}`;
    }
    return null;
};

/** A name for a copy that is not taken: "a copy.txt", "a copy 2.txt". */
export const copyName = (name: string, taken: string[]): string => {
    const dot = name.lastIndexOf(".");
    const [stem, end] =
        dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ""];
    for (let n = 1; ; n++) {
        const made = `${stem} copy${n === 1 ? "" : ` ${n}`}${end}`;
        if (!taken.includes(made)) return made;
    }
};

// ---- costs ----

/**
 * The estimated cost or refund, to show. Either is an ESTIMATE: the
 * network settles a transaction at the price of storage when it is
 * applied, and what others store and free before then moves that price;
 * the labels and notes say "estimated". The plugin gives it in the smallest
 * unit of the network's billing token, with neither the token's name nor
 * its decimals: a figure the page cannot write as a price. So it says
 * that, and never the raw number. None: this network does not charge for
 * storage, and the line is not shown.
 */
export const priceOf = (cost: Cost): string | null =>
    cost.billed ? "not available yet" : null;
export const PRICE_NOTE =
    "This network charges for storage. The page cannot show the estimated cost yet; the new storage above is what is charged for.";
export const REFUND_NOTE =
    "This network charges for storage. The storage released returns to your reserved disk, which is used before any is bought. No tokens are paid for it.";

// ---- why something did not happen ----

/** The store's own words, where they are not a person's. */
const PLAIN: [RegExp, string][] = [
    [/content ids?/gi, "address"],
    [/\bhandles?\b/gi, "address"],
    [/\bchunks\b/gi, "parts"],
    [/\bchunk\b/gi, "part"],
    [/\bpinned\b/gi, "kept"],
];

const HOST: Record<string, string> = {
    timeout: "The network did not answer in time. Try again.",
    unavailable: "Files cannot be reached right now. Try again in a moment.",
    "session-ended":
        "You were signed out or switched account while this was under way. Look at the list to see what was done.",
    "another-account":
        "You are signed in as another account now. Nothing was done.",
    "bad-arguments": "The page asked for this in a way Files does not take.",
    "no-method": "This version of Files cannot do that yet.",
};

/**
 * ANOTHER APP HAS TO ASK THE PERSON before what was pressed can be done
 * (a publish: the Accounts app asks whether Files may). The plugin's call
 * ended with `needs-user: <app> <id>: <that app's sentence>`. `sentence`:
 * the app's own words, the only part shown. `hop`: what the one button
 * hands to `plugin.proceed` on a page at the top of its own host (the
 * library says where to go; the page builds no address); empty in the
 * dock, where the person was asked on the spot and did not answer. Null:
 * any other failure.
 *
 * (The library's `needsUser` reads the same error. It is read here by its
 * shape because an answer without a hop is read too.)
 */
export type Asked = { sentence: string; hop: string };
const NEEDS_USER = "needs-user: ";
export const askedOf = (error: unknown): Asked | null => {
    const e = error as { message?: unknown; needs?: { hop?: unknown } } | null;
    if (!e || typeof e.message !== "string" || !e.message.startsWith(NEEDS_USER)) return null;
    const at = e.message.indexOf(": ", NEEDS_USER.length);
    return {
        sentence: at < 0 ? e.message.slice(NEEDS_USER.length) : e.message.slice(at + 2),
        hop: e.needs && typeof e.needs.hop === "string" ? e.needs.hop : "",
    };
};

/**
 * What the last press of Publish ended with, where it did not publish: a
 * refusal in plain words, or another app's question (`asked`).
 */
export type SiteNote = { text: string; asked?: Asked };

/** A failure in plain words. */
export const why = (error: unknown): string => {
    const e = error as { message?: string; source?: string; code?: string };
    if (e?.source === "host" && e.code && HOST[e.code]) return HOST[e.code];
    // (`declined: `: the person said no where an app asked. What follows is that app's own sentence.)
    let text = (e?.message ?? String(error)).trim().replace(/^declined: /, "");
    // (The resource service's words, inside Transact's run of the transaction: they are the refusal's text only while a callee's text is passed up, the open decision of doc/consensus/host-api.md 15.6.)
    if (/insufficient resource balance|not enough fuel/i.test(text))
        return "Your account does not have enough fuel to pay for this.";
    if (/sign in to change your files/i.test(text))
        return "Sign in to change your files.";
    if (/folder is too large/i.test(text))
        return "This folder is too large: a folder holds about 4500 files. Make folders inside it.";
    for (const [word, plain] of PLAIN) text = text.replace(word, plain);
    text = text.charAt(0).toUpperCase() + text.slice(1);
    return /[.!?]$/.test(text) ? text : `${text}.`;
};

/** The Accounts app, as the host names an app: by its account. */
const ACCOUNTS = "accounts";

/**
 * WHY A PRESS OF PUBLISH DID NOT PUBLISH, in plain words.
 *
 * ONE FAILURE HAS A LINE OF ITS OWN: the Accounts app is not signed in as the account in this browser. The publish
 * is one transaction the Accounts app's plugin adds the account's entry to, and the host signs it only where
 * Accounts too is signed in as the person here. At the page's own address every app is signed in by itself; inside
 * Home one sign-in is every app's. The host says WHICH app and WHICH account in fields of its reply, and those are
 * what is read: `not` is what the library's `notEntered(error)` gives (the hook asks it where the failure is
 * caught; null: the failure is not this one). No name is read out of the reply's sentence, and a failure without
 * the fields is not this one.
 *
 * The line names Accounts and what to do there, so it is said only where Accounts is the app. Which of the host's
 * three checks refused is not read: the line is the same for each. Every other failure, "not entered" of another
 * app among them, is said as `why` says it.
 */
export const whyNotPublished = (error: unknown, not: NotEntered | null): string =>
    not && not.app === ACCOUNTS
        ? `Not sent: this browser is not signed in to Accounts as ${not.account}. Sign in to Accounts as ${not.account} and publish again, or publish from Files inside Home.`
        : why(error);
