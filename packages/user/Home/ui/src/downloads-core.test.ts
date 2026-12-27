import { describe, expect, it } from "vitest";

import { PjsonObject, pjsonEncode } from "../../../../../external/psio/js/src/pjson";
import { type Downloads, type Platform, buttonOf, fileAddress, filesHost, notBuilt, listAddress, offerOf, platformName, platformOf, readDownloads, sizeText } from "./downloads-core";
import { readPjson } from "./pjson";

const SHA = "86e1eb6e4aeaa816f69dd4dcab8a2151f0ea34dc7ed4ccbbf9407ae5b15eec22";
const MAC_ARM = { os: "macos", arch: "arm64", path: "psibrowser-0.29.0-macos-arm64.tar.gz", size: 10758555, sha256: SHA, signed: "ad-hoc", notarized: false, note: "Light mode runs as downloaded." };
const DOCUMENT = { v: 1, program: "psibrowser", version: "0.29.0", commit: "3686a0aef", built: "2026-12-12", source: "rust/node/psibrowser", files: [MAC_ARM] };
const LIST = readDownloads(DOCUMENT)!;
const row = (os: string, arch: string) => ({ ...MAC_ARM, os, arch, path: `psibrowser-0.29.0-${os}-${arch}.tar.gz` });
const MANY: Downloads = { ...LIST, files: [MAC_ARM, row("macos", "x64"), row("linux", "x64"), row("windows", "x64")] };

const MAC_UA = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const WIN_UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const LINUX_UA = "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0";
const LINUX_ARM_UA = "Mozilla/5.0 (X11; Linux aarch64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const ANDROID_UA = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";
const IPHONE_UA = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1";
const CROS_UA = "Mozilla/5.0 (X11; CrOS x86_64 14541.0.0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const seen = (userAgent: string, more: Partial<{ maxTouchPoints: number; platform: string; architecture: string; bitness: string }> = {}) => ({ userAgent, maxTouchPoints: 0, ...more });

describe("which platform this is: the browser's structured word where it has one, else the user agent", () => {
    const matrix: [string, Parameters<typeof platformOf>[0], Platform][] = [
        ["a Mac that says its processor (Chromium)", seen(MAC_UA, { platform: "macOS", architecture: "arm", bitness: "64" }), { os: "macos", arch: "arm64" }],
        ["an Intel Mac that says so", seen(MAC_UA, { platform: "macOS", architecture: "x86", bitness: "64" }), { os: "macos", arch: "x64" }],
        ["a Mac by its user agent only (Safari, Firefox): the processor is not guessed", seen(MAC_UA), { os: "macos", arch: "unknown" }],
        ["a Mac whose structured word has no processor yet", seen(MAC_UA, { platform: "macOS" }), { os: "macos", arch: "unknown" }],
        ["Windows by its structured word", seen(WIN_UA, { platform: "Windows", architecture: "x86", bitness: "64" }), { os: "windows", arch: "x64" }],
        ["Windows on ARM by its structured word (its user agent says x64)", seen(WIN_UA, { platform: "Windows", architecture: "arm", bitness: "64" }), { os: "windows", arch: "arm64" }],
        ["Windows by its user agent", seen(WIN_UA), { os: "windows", arch: "x64" }],
        ["a 32-bit Windows is no x64", seen(WIN_UA, { platform: "Windows", architecture: "x86", bitness: "32" }), { os: "windows", arch: "unknown" }],
        ["Linux by its user agent", seen(LINUX_UA), { os: "linux", arch: "x64" }],
        ["Linux on ARM by its user agent", seen(LINUX_ARM_UA), { os: "linux", arch: "arm64" }],
        ["THE STRUCTURED WORD WINS over the user agent", seen(MAC_UA, { platform: "Linux", architecture: "x86", bitness: "64" }), { os: "linux", arch: "x64" }],
        ["Android", seen(ANDROID_UA, { platform: "Android", architecture: "arm" }), { os: "android", arch: "unknown" }],
        ["Android by its user agent", seen(ANDROID_UA), { os: "android", arch: "unknown" }],
        ["an iPhone", seen(IPHONE_UA, { maxTouchPoints: 5 }), { os: "ios", arch: "unknown" }],
        ["an iPad that says it is a Mac", seen(MAC_UA, { maxTouchPoints: 5 }), { os: "ios", arch: "unknown" }],
        ["an iPhone, whatever a structured word says", seen(IPHONE_UA, { maxTouchPoints: 5, platform: "macOS", architecture: "arm" }), { os: "ios", arch: "unknown" }],
        ["a Chromebook", seen(CROS_UA), { os: "chromeos", arch: "x64" }],
        ["something unknown", seen("Something/1.0"), { os: "unknown", arch: "unknown" }],
    ];
    for (const [what, device, platform] of matrix) it(what, () => expect(platformOf(device)).toEqual(platform));
});

describe("what is offered to a platform", () => {
    // THE MATRIX: the list, the platform, what is offered.
    it("the platform's own build: one button", () => {
        expect(offerOf(LIST, { os: "macos", arch: "arm64" })).toEqual({ kind: "file", file: LIST.files[0], sure: true });
        expect(offerOf(MANY, { os: "linux", arch: "x64" })).toMatchObject({ kind: "file", sure: true, file: { os: "linux", arch: "x64" } });
        expect(offerOf(MANY, { os: "macos", arch: "x64" })).toMatchObject({ kind: "file", file: { arch: "x64" } });
    });
    it("a Mac whose processor is not known, with one Mac build: that build, and the button says which processor it is for", () => {
        const offer = offerOf(LIST, { os: "macos", arch: "unknown" });
        expect(offer).toEqual({ kind: "file", file: LIST.files[0], sure: false });
        expect(buttonOf(LIST.files[0])).toBe("Download for macOS (Apple silicon)");
    });
    it("a Mac whose processor is not known, with two Mac builds: both, to choose from", () => {
        const offer = offerOf(MANY, { os: "macos", arch: "unknown" });
        expect(offer.kind).toBe("choose");
        expect(offer.kind === "choose" && offer.files.map((file) => buttonOf(file))).toEqual(["Download for macOS (Apple silicon)", "Download for macOS (Intel)"]);
    });
    it("A PLATFORM WITH NO BUILD HAS NO FILE: it is said, by its name", () => {
        const none: [Platform, string][] = [
            [{ os: "macos", arch: "x64" }, "Not built for macOS (Intel) yet."],
            [{ os: "windows", arch: "x64" }, "Not built for Windows (x64) yet."],
            [{ os: "windows", arch: "unknown" }, "Not built for Windows yet."],
            [{ os: "linux", arch: "arm64" }, "Not built for Linux (arm64) yet."],
            [{ os: "chromeos", arch: "x64" }, "Not built for ChromeOS (x64) yet."],
            [{ os: "android", arch: "unknown" }, "Not built for Android yet."],
            [{ os: "ios", arch: "unknown" }, "Not built for iOS yet."],
            [{ os: "unknown", arch: "unknown" }, "Not built for this device yet."],
        ];
        for (const [platform, words] of none) {
            const offer = offerOf(LIST, platform);
            expect(offer.kind, words).toBe("none");
            expect(offer.kind === "none" && notBuilt(offer.platform)).toBe(words);
        }
        // (The same Mac build is not offered to an Intel Mac that said it is one.)
        expect(offerOf(MANY, { os: "linux", arch: "arm64" }).kind).toBe("none");
    });
    it("a network with no list: said, and nothing offered", () => {
        expect(offerOf(undefined, { os: "macos", arch: "arm64" })).toEqual({ kind: "unpublished" });
        expect(offerOf({ ...LIST, files: [] }, { os: "macos", arch: "arm64" }).kind).toBe("none");
    });
    it("platforms are called what people call them", () => {
        expect([platformName({ os: "macos", arch: "arm64" }), platformName({ os: "macos", arch: "x64" }), platformName({ os: "windows", arch: "arm64" }), platformName({ os: "linux", arch: "unknown" })]).toEqual(["macOS (Apple silicon)", "macOS (Intel)", "Windows (arm64)", "Linux"]);
    });
});

describe("the list of downloads", () => {
    it("is pjson, written and read by psio's own codec: what pack.mjs writes reads back", () => {
        const bytes = pjsonEncode(DOCUMENT);
        expect(readDownloads(readPjson(bytes))).toEqual(LIST);
        expect(readDownloads(readPjson(pjsonEncode(new PjsonObject([["v", 1n], ["program", "p"], ["version", "1"], ["files", []]]))))).toEqual({ program: "p", version: "1", commit: "", built: "", source: "", files: [] });
        expect(readPjson(new Uint8Array([1, 2, 3]))).toBeUndefined();
        expect(readDownloads(readPjson(new TextEncoder().encode(JSON.stringify(DOCUMENT))))).toBeUndefined();
    });
    it("holds each file to a name of the folder, a size and a whole SHA-256; a file that is not well said is left out", () => {
        const bad = [
            { ...MAC_ARM, path: "../../etc/passwd" },
            { ...MAC_ARM, path: "https://elsewhere.example/x.tar.gz" },
            { ...MAC_ARM, path: "a/b.tar.gz" },
            { ...MAC_ARM, sha256: SHA.slice(1) },
            { ...MAC_ARM, sha256: SHA.toUpperCase() },
            { ...MAC_ARM, size: 0 },
            { ...MAC_ARM, size: "10758555" },
            { ...MAC_ARM, os: undefined },
            null,
        ];
        expect(readDownloads({ ...DOCUMENT, files: [...bad, MAC_ARM] })!.files).toEqual([MAC_ARM]);
        for (const not of [null, "x", 7, {}, { ...DOCUMENT, v: 2 }, { ...DOCUMENT, files: "none" }, { ...DOCUMENT, program: 7 }]) expect(readDownloads(not)).toBeUndefined();
    });
    it("is in the network's Files, in the dock's own account's folder, and a file is downloaded from the Files' own address", () => {
        expect(listAddress("alice")).toBe("/proxy/ipfs/@home/downloads/downloads.pjson");
        // FOR A VISITOR, AND BEFORE IT IS KNOWN WHO IS SIGNED IN, THERE IS NO ADDRESS: the list is not asked for.
        expect(listAddress(null)).toBeUndefined();
        expect(listAddress(undefined)).toBeUndefined();
        expect(filesHost("home.psinet.example")).toBe("ipfs.psinet.example");
        expect(fileAddress({ protocol: "https:", host: "home.psinet.example:8443" }, MAC_ARM)).toBe("https://ipfs.psinet.example:8443/@home/downloads/psibrowser-0.29.0-macos-arm64.tar.gz");
        // NEVER THE DEPRECATED SITES SERVICE.
        expect(`${listAddress("alice")} ${fileAddress({ protocol: "https:", host: "home.psinet.example" }, MAC_ARM)}`).not.toMatch(/sites/);
    });
    it("says a size as people read one", () => {
        expect([sizeText(10758555), sizeText(503), sizeText(45_300), sizeText(30_315_952)]).toEqual(["10.8 MB", "503 bytes", "45 kB", "30.3 MB"]);
    });
});
