// THE DESKTOP APP'S DOWNLOAD, OFFERED: one component, in the sheet "Improve your experience" (pwa.ts) and on the page
// of ways (ways.ts). README, decision 41. What it says is downloads-core.ts's; this file asks for the list and draws.
//
//   - THE LIST is asked once for a page, from the network's Files through the dock's own host, and read as pjson.
//   - THE PLATFORM is the browser's structured word where it has one (`navigator.userAgentData`, and its
//     `architecture` asked for), else the user agent (downloads-core.ts `platformOf`).
//   - THE BUTTON IS A LINK to the file's own address in the network's Files: the browser downloads it from there.
//     Beside it: the version, the size, where it comes from, and its SHA-256 to check the file against.
//   - NO BUILD, NO BUTTON: "Not built for <platform> yet", and the way to build from source.
import { type DownloadFile, type Downloads, type Platform, LIST_ADDRESS, NOT_NOTARIZED, UNPUBLISHED, buttonOf, fileAddress, filesHost, fromFiles, notBuilt, offerOf, platformName, platformOf, readDownloads, sizeText } from "./downloads-core";
import "./downloads.css";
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
type Said = { platform?: string; getHighEntropyValues?: (hints: string[]) => Promise<{ platform?: string; architecture?: string; bitness?: string }> };
const ask = () => {
    if (asked) return;
    asked = true;
    const told = () => {
        for (const fn of listeners) fn();
    };
    void (async () => {
        try {
            const reply = await fetch(LIST_ADDRESS, { cache: "no-store" });
            list = reply.ok ? (readDownloads(readPjson(new Uint8Array(await reply.arrayBuffer()))) ?? null) : null;
        } catch {
            list = null;
        }
        told();
    })();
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
    said: () => JSON.stringify([list === undefined ? "asking" : list, platform]),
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
