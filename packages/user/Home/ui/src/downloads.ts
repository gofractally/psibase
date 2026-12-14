// THE DESKTOP APP'S DOWNLOAD, OFFERED: one component, in the sheet "Improve your experience" (pwa.ts) and on the page
// of ways (ways.ts). README, decision 41. What it says is downloads-core.ts's; this file asks for the list and draws.
//
//   - THE LIST is asked once for an account, from the network's Files through the dock's own host, and read as pjson.
//     FOR A VISITOR IT IS NOT ASKED (asks.ts: a visitor's Home asks nothing of other apps), and the block is not
//     shown: `downloads.openAs` says who the page is open as, and until it has, nothing is asked either.
//   - THE PLATFORM is the browser's structured word where it has one (`navigator.userAgentData`, and its
//     `architecture` asked for), else the user agent (downloads-core.ts `platformOf`).
//   - THE BUTTON IS A LINK to the file's own address in the network's Files: the browser downloads it from there.
//     Beside it: the version, the size, where it comes from, and its SHA-256 to check the file against.
//   - NO BUILD, NO BUTTON: "Not built for <platform> yet", and the way to build from source.
import { type DownloadFile, type Downloads, type Platform, listAddress, NOT_NOTARIZED, UNPUBLISHED, buttonOf, fileAddress, filesHost, fromFiles, notBuilt, offerOf, platformName, platformOf, readDownloads, sizeText } from "./downloads-core";
import "./downloads.css";
import { type Who, mayAskApps } from "./asks";
import { readPjson } from "./pjson";

type Kid = Node | string;
const el = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Record<string, string> = {}, ...kids: Kid[]) => {
    const made = document.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) made.setAttribute(name, value);
    made.append(...kids);
    return made;
};

/** The list: `undefined` while it is asked for, `null` where the network has none. */
let list: Downloads | null | undefined;
let platform: Platform = platformOf({ userAgent: navigator.userAgent, maxTouchPoints: navigator.maxTouchPoints ?? 0 });
const listeners = new Set<() => void>();
let asked = false;
let platformAsked = false;
/** Who the page is open as (`downloads.openAs`): the list is asked for an account, and for nobody else. */
let who: Who;
type Said = { platform?: string; getHighEntropyValues?: (hints: string[]) => Promise<{ platform?: string; architecture?: string; bitness?: string }> };
const told = () => {
    for (const fn of listeners) fn();
};
const ask = () => {
    const address = listAddress(who);
    if (asked || !address) return;
    asked = true;
    const as = who;
    void (async () => {
        let got: Downloads | null;
        try {
            const reply = await fetch(address, { cache: "no-store" });
            got = reply.ok ? (readDownloads(readPjson(new Uint8Array(await reply.arrayBuffer()))) ?? null) : null;
        } catch {
            got = null;
        }
        // (Asked as an account that is no longer the one the page is open as: not its answer to show.)
        if (who !== as) return;
        list = got;
        told();
    })();
    if (platformAsked) return;
    platformAsked = true;
    void (async () => {
        const said = (navigator as { userAgentData?: Said }).userAgentData;
        if (!said) return;
        const high = await said.getHighEntropyValues?.(["architecture", "bitness"]).catch(() => undefined);
        platform = platformOf({ userAgent: navigator.userAgent, maxTouchPoints: navigator.maxTouchPoints ?? 0, platform: high?.platform ?? said.platform, architecture: high?.architecture, bitness: high?.bitness });
        told();
    })();
};

export const downloads = {
    /** `fn` is called when the block would now read differently (the list came, the platform was told). */
    onChange: (fn: () => void) => void listeners.add(fn),
    /** What the block says now, as one line: a caller that redraws only on a change compares it. */
    said: () => JSON.stringify([!mayAskApps(who) ? "nobody" : list === undefined ? "asking" : list, platform]),
    /** Who the page is open as: an account, nobody (`null`), or not known yet. Another than before: what was read is let go. */
    openAs: (next: Who) => {
        if (next === who) return;
        who = next;
        list = undefined;
        asked = false;
        told();
    },
    /** Whether the block is shown at all: only to an account that is signed in. */
    shown: () => mayAskApps(who),
};

const row = (file: DownloadFile, at: { protocol: string; host: string }) =>
    el("li", {}, el("a", { href: fileAddress(at, file), download: file.path }, platformName(file)), ` ${sizeText(file.size)}`);

/**
 * THE BLOCK, as it is now. `build`: where "How to build it" leads (the page of ways' own part; on that page, the
 * part itself); `id`: a prefix for what a test looks for.
 */
export const downloadBlock = (opts: { id: string; build: { href: string; words: string } }): HTMLElement => {
    ask();
    const at = { protocol: location.protocol, host: location.host };
    const made = el("div", { class: "d", id: `${opts.id}-downloads` });
    // NOT FOR A VISITOR, nor before it is known who the page is open as: nothing was asked, and nothing is shown.
    if (!mayAskApps(who)) {
        made.dataset.state = "nobody";
        made.hidden = true;
        return made;
    }
    const how = () => el("a", { class: "d-how", id: `${opts.id}-build`, href: opts.build.href }, opts.build.words);
    if (list === undefined) {
        made.dataset.state = "asking";
        made.append(el("p", { class: "d-quiet" }, "Looking for a download…"), how());
        return made;
    }
    const offer = offerOf(list ?? undefined, platform);
    made.dataset.state = offer.kind;
    const all = list?.files ?? [];
    const others = () =>
        all.length
            ? [el("details", { class: "d-others", id: `${opts.id}-others` }, el("summary", {}, "Other platforms"), el("ul", {}, ...all.map((file) => row(file, at))), el("p", { class: "d-quiet" }, "Any other platform: build it from source."))]
            : [];
    const facts = (file: DownloadFile) => [
        el("p", { class: "d-fact" }, `${list?.program ?? ""} ${list?.version ?? ""}${list?.built ? `, built ${list.built}` : ""} · ${sizeText(file.size)}. ${fromFiles(filesHost(at.host))}`),
        el("p", { class: "d-sha" }, "SHA-256 ", el("code", {}, file.sha256)),
        ...(file.os === "macos" && file.notarized === false ? [el("p", { class: "d-warn" }, NOT_NOTARIZED)] : []),
        ...(file.note ? [el("p", { class: "d-quiet" }, file.note)] : []),
    ];
    if (offer.kind === "file") {
        made.append(
            el("div", { class: "d-main" }, ...facts(offer.file)),
            ...others(),
            el("div", { class: "d-acts" }, how(), el("a", { class: "d-get", id: `${opts.id}-download`, href: fileAddress(at, offer.file), download: offer.file.path }, buttonOf(offer.file))),
        );
        return made;
    }
    if (offer.kind === "choose") {
        made.append(el("p", { class: "d-quiet" }, "Choose the one for this computer’s processor:"), ...offer.files.flatMap((file) => [el("a", { class: "d-get", href: fileAddress(at, file), download: file.path }, buttonOf(file)), ...facts(file)]), ...others(), el("div", { class: "d-acts" }, how()));
        return made;
    }
    // NO BUILD FOR THIS PLATFORM, or no list on this network: said, and no button that would lead nowhere.
    made.append(el("p", { class: "d-none", id: `${opts.id}-nobuild` }, offer.kind === "none" ? notBuilt(offer.platform) : UNPUBLISHED, " It is built from source."), ...others(), el("div", { class: "d-acts" }, how()));
    return made;
};
