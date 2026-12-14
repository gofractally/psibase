// THE DESKTOP APP'S DOWNLOADS: what the list says, which of its files is this device's, and the words (downloads.ts
// fetches the list and draws; `downloads/pack.mjs` writes it and `downloads/publish.sh` publishes it). README,
// decision 41.
//
// The files and their list are IN THE NETWORK'S FILES (the Files service, `ipfs`), in the folder `downloads` of the
// account `home`: the dock's own account, so the list is at one fixed place in the files of the app that offers it.
// The list is one pjson document, `downloads.pjson`.
//
// A PLATFORM WITH NO BUILD HAS NO BUTTON: it is said, with the way to build from source. This file draws nothing
// and reads nothing of the browser.

/** One archive. */
import { type Who, throughHome } from "./asks";

export interface DownloadFile {
    /** `macos`, `windows`, `linux`. */
    os: string;
    /** `arm64`, `x64`. */
    arch: string;
    /** Its name in the folder. */
    path: string;
    size: number;
    /** 64 hex digits. */
    sha256: string;
    /** macOS: how it is signed (`ad-hoc`, `developer-id`, `none`), as the packing machine's own tools said. */
    signed?: string;
    notarized?: boolean;
    note?: string;
}

export interface Downloads {
    program: string;
    version: string;
    commit: string;
    /** The day it was built, `YYYY-MM-DD`. */
    built: string;
    /** Where the source is, in the network's repository. */
    source: string;
    files: DownloadFile[];
}

/** Whose files they are, and the folder. */
export const DOWNLOADS_ACCOUNT = "home";
export const DOWNLOADS_FOLDER = "downloads";
export const DOWNLOADS_LIST = "downloads.pjson";
/**
 * The list's address, asked through the dock's own host (its policy lets a page of the dock ask nowhere else) FOR
 * WHO IS SIGNED IN. For a visitor there is none (asks.ts): the list is not asked for, and the block is not shown.
 */
export const listAddress = (who: Who): string | undefined => throughHome(who, "ipfs", `/@${DOWNLOADS_ACCOUNT}/${DOWNLOADS_FOLDER}/${DOWNLOADS_LIST}`);
/** The host of the network's Files, from the dock's (`home.<network>[:port]`). */
export const filesHost = (dockHost: string) => `ipfs.${dockHost.slice(dockHost.indexOf(".") + 1)}`;
/** A file's own address in the network's Files: where the browser downloads it from. */
export const fileAddress = (at: { protocol: string; host: string }, file: Pick<DownloadFile, "path">) => `${at.protocol}//${filesHost(at.host)}/@${DOWNLOADS_ACCOUNT}/${DOWNLOADS_FOLDER}/${file.path}`;

const str = (value: unknown, max = 200): string | undefined => (typeof value === "string" && value.length <= max ? value : undefined);
const FILE_NAME = /^[A-Za-z0-9][A-Za-z0-9._-]{0,120}$/;

/** The list, from the document's plain values (pjson.ts); undefined: it is not one. A file that is not well said is left out. */
export const readDownloads = (document: unknown): Downloads | undefined => {
    const said = document as { v?: unknown; program?: unknown; version?: unknown; commit?: unknown; built?: unknown; source?: unknown; files?: unknown } | null;
    if (!said || typeof said !== "object" || said.v !== 1 || !Array.isArray(said.files)) return undefined;
    const program = str(said.program, 40);
    const version = str(said.version, 40);
    if (!program || !version) return undefined;
    const files: DownloadFile[] = [];
    for (const one of said.files as { os?: unknown; arch?: unknown; path?: unknown; size?: unknown; sha256?: unknown; signed?: unknown; notarized?: unknown; note?: unknown }[]) {
        const os = str(one?.os, 20);
        const arch = str(one?.arch, 20);
        const path = str(one?.path);
        const sha256 = str(one?.sha256);
        if (!os || !arch || !path || !FILE_NAME.test(path) || !sha256 || !/^[0-9a-f]{64}$/.test(sha256) || typeof one.size !== "number" || !Number.isSafeInteger(one.size) || one.size <= 0) continue;
        files.push({ os, arch, path, size: one.size, sha256, ...(str(one.signed, 40) ? { signed: str(one.signed, 40) } : {}), ...(typeof one.notarized === "boolean" ? { notarized: one.notarized } : {}), ...(str(one.note, 400) ? { note: str(one.note, 400) } : {}) });
    }
    return { program, version, commit: str(said.commit, 80) ?? "", built: str(said.built, 20) ?? "", source: str(said.source) ?? "", files };
};

/** The device, for choosing a download. */
export interface Platform {
    os: "macos" | "windows" | "linux" | "chromeos" | "android" | "ios" | "unknown";
    arch: "arm64" | "x64" | "unknown";
}

/**
 * WHICH PLATFORM THIS IS. The browser's own structured word where it has one (`navigator.userAgentData`: `platform`,
 * and `architecture` with `bitness`, which a page must ask for); else the user agent. A Mac's user agent says
 * "Intel" on every Mac, so without the structured word a Mac's processor is `unknown`, and is not guessed.
 */
export const platformOf = (seen: { userAgent: string; maxTouchPoints: number; platform?: string; architecture?: string; bitness?: string }): Platform => {
    const ua = seen.userAgent;
    const arch: Platform["arch"] = seen.architecture === "arm" ? "arm64" : seen.architecture === "x86" ? (seen.bitness === "32" ? "unknown" : "x64") : "unknown";
    // (An iPad says it is a Mac; it has touch, and a Mac has none.)
    if (/iPad|iPhone|iPod/.test(ua) || (/Macintosh/.test(ua) && seen.maxTouchPoints > 1)) return { os: "ios", arch: "unknown" };
    const named: Readonly<Record<string, Platform["os"]>> = { macOS: "macos", Windows: "windows", Linux: "linux", "Chrome OS": "chromeos", "Chromium OS": "chromeos", Android: "android", iOS: "ios" };
    const byWord = seen.platform ? named[seen.platform] : undefined;
    if (byWord) return { os: byWord, arch: byWord === "android" || byWord === "ios" ? "unknown" : arch };
    if (/Android/.test(ua)) return { os: "android", arch: "unknown" };
    if (/CrOS/.test(ua)) return { os: "chromeos", arch: /aarch64|arm/i.test(ua) ? "arm64" : /x86_64/.test(ua) ? "x64" : "unknown" };
    if (/Windows/.test(ua)) return { os: "windows", arch: /ARM64/i.test(ua) ? "arm64" : /Win64|x64|WOW64/.test(ua) ? "x64" : "unknown" };
    if (/Macintosh|Mac OS X/.test(ua)) return { os: "macos", arch: "unknown" };
    if (/Linux|X11/.test(ua)) return { os: "linux", arch: /aarch64|arm64/i.test(ua) ? "arm64" : /x86_64|amd64/i.test(ua) ? "x64" : "unknown" };
    return { os: "unknown", arch: "unknown" };
};

const OS_NAMES: Readonly<Record<string, string>> = { macos: "macOS", windows: "Windows", linux: "Linux", chromeos: "ChromeOS", android: "Android", ios: "iOS" };
/** A platform as it is said: "macOS (Apple silicon)", "macOS (Intel)", "Windows (x64)", "Linux (arm64)", "macOS". */
export const platformName = (platform: { os: string; arch: string }): string => {
    const os = OS_NAMES[platform.os] ?? platform.os;
    if (platform.os === "unknown") return "this device";
    if (platform.arch === "unknown") return os;
    if (platform.os === "macos") return `${os} (${platform.arch === "arm64" ? "Apple silicon" : platform.arch === "x64" ? "Intel" : platform.arch})`;
    return `${os} (${platform.arch})`;
};

/**
 * WHAT IS OFFERED TO THIS DEVICE.
 * - `file`: its platform's archive. `sure`: the processor was told too; false: the system has one build and the
 *   processor is not known (a Mac in Safari), so the button names the processor it is for.
 * - `choose`: the system has several builds and the processor is not known: all of them, named.
 * - `none`: no build for this platform ("Not built for <platform> yet"): NO BUTTON, the way to build instead.
 * - `unpublished`: this network has no list.
 */
export type Offer = { kind: "file"; file: DownloadFile; sure: boolean } | { kind: "choose"; files: DownloadFile[] } | { kind: "none"; platform: string } | { kind: "unpublished" };

export const offerOf = (list: Downloads | undefined, platform: Platform): Offer => {
    if (!list) return { kind: "unpublished" };
    const mine = list.files.filter((file) => file.os === platform.os);
    if (platform.arch !== "unknown") {
        const file = mine.find((one) => one.arch === platform.arch);
        return file ? { kind: "file", file, sure: true } : { kind: "none", platform: platformName(platform) };
    }
    if (mine.length === 1) return { kind: "file", file: mine[0], sure: false };
    return mine.length ? { kind: "choose", files: mine } : { kind: "none", platform: platformName(platform) };
};

/** The words of a file's button. */
export const buttonOf = (file: Pick<DownloadFile, "os" | "arch">) => `Download for ${platformName(file)}`;
export const notBuilt = (platform: string) => `Not built for ${platform} yet.`;
export const UNPUBLISHED = "No download is published on this network.";

/** A size as it is said: "10.3 MB". */
export const sizeText = (bytes: number): string => (bytes >= 1_000_000 ? `${(bytes / 1_000_000).toFixed(1)} MB` : bytes >= 1000 ? `${Math.round(bytes / 1000)} kB` : `${bytes} bytes`);

/** What is said of a macOS file that Apple has not notarized. */
export const NOT_NOTARIZED = "Not notarized by Apple: macOS will not open it until you take its download mark off in Terminal. The README inside says how.";
/** Where a file comes from, said. */
export const fromFiles = (host: string) => `From the network’s file store (${host}).`;
