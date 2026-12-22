// THE DOCK'S ONE OFFER OF A BETTER WAY, AS IT IS DRAWN (improve-view.ts), and the words of the warning it gives in a
// browser tab (ways-core.ts): built here from records in place of elements, with no page.
import { describe, expect, it } from "vitest";

import { IMPROVE_CLOSES, IMPROVE_OPENS, type ImproveSaid, improveRow, improveSheet } from "./improve-view";
import { APP, HERE_WEB, HISTORY_WARNING, warningOf } from "./ways-core";

type Made = { tag: string; attrs: Record<string, string>; kids: (Made | string)[] };
const el = ((tag: string, attrs: Record<string, string> = {}, ...kids: (Made | string)[]) => ({ tag, attrs, kids })) as unknown as Parameters<typeof improveSheet>[0];
/** The offer's glyph, as a record that says what it is. */
const glyph = (() => ({ tag: "triangle", attrs: {}, kids: [] })) as unknown as Parameters<typeof improveSheet>[1];
/** What pwa.ts hands in: the steps for this browser, and the download for this computer. */
const HOW = { tag: "steps", attrs: {}, kids: ["How to install it here."] } as unknown as Node;
const DOWNLOAD = { tag: "download", attrs: {}, kids: ["The download for this computer."] } as unknown as Node;

const CHROME = { userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36", maxTouchPoints: 0 };
const IPHONE = { userAgent: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1", maxTouchPoints: 5 };
const TAB: ImproveSaid = { level: "web", device: CHROME, network: "Lab", host: "lab.example", shellKept: true, how: HOW, download: DOWNLOAD };

const drawn = (said: Partial<ImproveSaid> = {}) => improveSheet(el, glyph, { ...TAB, ...said }) as unknown as Made[];
/** Every record under `nodes`, itself included, in the document's order. */
const all = (nodes: (Made | string)[]): Made[] => nodes.flatMap((node) => (typeof node === "string" ? [] : [node, ...all(node.kids)]));
const text = (node: Made | string): string => (typeof node === "string" ? node : node.kids.map(text).join(""));
const byId = (nodes: Made[], id: string) => all(nodes).find((node) => node.attrs.id === id);
/** The sheet's parts that have a name, in the order they are drawn. */
const order = (nodes: Made[]) => all(nodes).flatMap((node) => (node.attrs.id ? [node.attrs.id] : []));

const WARNING = "Your history on this device may be lost in a browser tab. Install the app or use the desktop app to keep it.";

describe("the warning of a browser tab, in words", () => {
    it("says plainly that the history on this device may be lost in a browser tab, and the two ways out", () => {
        expect(HISTORY_WARNING).toBe(WARNING);
    });
    it("names its second way out as that way's card is named, and by no other name: the desktop app", () => {
        expect([HISTORY_WARNING.toLowerCase().includes(APP.title.toLowerCase()), /node/i.test(HISTORY_WARNING)]).toEqual([true, false]);
        const sheet = drawn();
        expect(text(byId(sheet, "improve-warn")!).toLowerCase()).toContain(text(byId(sheet, "improve-app-head")!).toLowerCase());
    });
    it("is given in a browser tab, and neither in the installed app nor on a node of the person's own", () => {
        expect([warningOf("web"), warningOf("installed"), warningOf("light"), warningOf("full")]).toEqual([WARNING, undefined, undefined, undefined]);
    });
    it("is not said a second time by the line that says where the person is", () => {
        expect(HERE_WEB).toBe("You are here: Web, a browser tab. It works, but you take the word of the {provider} for everything.");
    });
});

describe('the sheet "Improve your experience"', () => {
    it("in a browser tab: its name, the network, where the person is, the warning, then the two ways out, in that order", () => {
        expect(order(drawn())).toEqual(["improve-head", "improve-net", "improve-here", "improve-warn", "improve-installed", "improve-installed-head", "improve-gains", "improve-app", "improve-app-head"]);
    });
    it("the warning is the offer's own triangle and then the sentence, whole", () => {
        const warn = byId(drawn(), "improve-warn")!;
        expect([warn.kids.map((kid) => (kid as Made).tag), text(warn)]).toEqual([["triangle", "span"], WARNING]);
    });
    it("what may be lost is said once: no other line of the sheet says it, and the line before it says where the person is and whose word they take, with who that is", () => {
        const sheet = drawn();
        const others = sheet.filter((node) => node.attrs.id !== "improve-warn").map(text).join(" ");
        expect([text(byId(sheet, "improve-here")!), /may be lost|history/i.test(others)]).toEqual(["You are here: Web, a browser tab. It works, but you take the word of the provider (lab.example) for everything.", false]);
    });
    it("the two ways out are the two cards under it: installing, by the device's own name for it and marked the next step, then the desktop app with its modes", () => {
        const sheet = drawn();
        const installed = byId(sheet, "improve-installed")!;
        const app = byId(sheet, "improve-app")!;
        expect([text(installed.kids[0]), text(byId(sheet, "improve-installed-head")!), text(byId(drawn({ device: IPHONE }), "improve-installed-head")!), text(byId(sheet, "improve-app-head")!)]).toEqual(["Next step", "Install as an app", "Install to Home Screen", "Desktop app"]);
        expect(all([app]).filter((node) => node.attrs.class === "up-mode").map((mode) => [mode.attrs["data-mode"], text(mode.kids[0]), mode.kids.length > 2 ? text(mode.kids[2]) : null])).toEqual([
            ["light", "Light", null],
            ["state", "Full State", "Not built into the app yet."],
            ["full", "Full Validator", null],
        ]);
    });
    it("in the installed app, and on a node of the person's own, there is no warning, and installing is not marked the next step", () => {
        for (const level of ["installed", "light", "full"] as const) {
            const sheet = drawn({ level });
            expect([level, byId(sheet, "improve-warn"), text(byId(sheet, "improve-installed")!.kids[0]), /may be lost/.test(sheet.map(text).join(" "))]).toEqual([level, undefined, "Install as an appprogressive web app", false]);
        }
        expect([text(byId(drawn({ level: "installed" }), "improve-here")!), text(byId(drawn({ level: "full" }), "improve-here")!)]).toEqual(["You are here: Installed as an app.", "You are here: Desktop app, Full Validator."]);
    });
    it("the network is said by its name, with its logo where it has one", () => {
        const pictures = (said: Partial<ImproveSaid>) => byId(drawn(said), "improve-net")!.kids.map((kid) => [(kid as Made).tag, (kid as Made).attrs.src ?? text(kid)]);
        expect([pictures({}), pictures({ logo: "data:image/png;base64,AAAA" })]).toEqual([[["b", "Lab"]], [["img", "data:image/png;base64,AAAA"], ["b", "Lab"]]]);
    });
    it("what installing gives: the first reason first, for this browser; then the rest, with what only a kept shell gives said only where the shell is kept", () => {
        const gains = (said: Partial<ImproveSaid>) => byId(drawn(said), "improve-gains")!.kids.map(text);
        const lead = "Keeps what is yours. Chrome may clear what a site has stored on this device when the device runs short of room. The installed app asks Chrome to keep it, which it grants an installed app: it is then not cleared to make room, and keeps your settings and data on this device.";
        expect(gains({ level: "installed" })).toEqual([lead, "Remembers your settings from one visit to the next.", "Opens with no network (some apps inside still need it today).", "A window of its own: apps stay inside it.", "Starts faster."]);
        expect(gains({ level: "installed", shellKept: false })).toEqual([lead, "Remembers your settings from one visit to the next.", "A window of its own: apps stay inside it."]);
    });
    it("UNDER THE WARNING THE FIRST REASON IS NOT SAID A SECOND TIME: the card's first line says only what the warning does not, how this browser clears a tab's and not the installed app's, with no line in bold over it", () => {
        const lead = (said: Partial<ImproveSaid>) => byId(drawn(said), "improve-gains")!.kids[0] as Made;
        const under = lead({});
        expect([text(under), under.kids.map((kid) => (typeof kid === "string" ? "words" : kid.tag))]).toEqual(["Chrome may clear what a site has stored on this device when the device runs short of room. The installed app asks Chrome to keep it, which it grants an installed app.", ["words"]]);
        expect(text(lead({ device: IPHONE }))).toBe("Safari clears what a site has stored on this device when about seven days of using Safari pass without a visit to it. An app on your Home Screen is not cleared that way.");
        // (The rest of the card is as it is anywhere.)
        expect(byId(drawn(), "improve-gains")!.kids.slice(1).map(text)).toEqual(["Remembers your settings from one visit to the next.", "Opens with no network (some apps inside still need it today).", "A window of its own: apps stay inside it.", "Starts faster."]);
        // (With no warning over the card, the reason whole, under its line in bold.)
        for (const level of ["installed", "light", "full"] as const) expect([level, lead({ level }).kids.map((kid) => (typeof kid === "string" ? "words" : kid.tag))]).toEqual([level, ["b", "words", "words"]]);
    });
    it("how to install stands at the foot of the first card, and the download at the foot of the second; with no download, a line says where the desktop app is had", () => {
        const feet = (said: ImproveSaid) => {
            const sheet = improveSheet(el, glyph, said) as unknown as Made[];
            return [byId(sheet, "improve-installed")!.kids.at(-1), byId(sheet, "improve-app")!.kids.at(-1)].map((foot) => text(foot!));
        };
        const { download: _none, ...phone } = TAB;
        expect([feet(TAB), feet(phone)]).toEqual([
            ["How to install it here.", "The download for this computer."],
            ["How to install it here.", "On a computer. Open Lab there to download it. On a phone, installing to the Home Screen is the way."],
        ]);
    });
    it('"Done" is what closes it', () => {
        const done = all(drawn()).filter((node) => node.tag === "button");
        expect(done.map((press) => [text(press), press.attrs["data-pwa"], press.attrs.type])).toEqual([["Done", IMPROVE_CLOSES, "button"]]);
        expect([IMPROVE_OPENS, IMPROVE_CLOSES]).toEqual(["improve", "improve-close"]);
    });
});

describe("the offer as a row of the network's panel", () => {
    it("the triangle where a row's mark is, the offer's words, and a chevron; a press on it opens the sheet", () => {
        const row = improveRow(el, glyph) as unknown as Made;
        expect([row.tag, row.attrs.id, row.attrs.class, row.attrs["data-pwa"], row.attrs["aria-haspopup"]]).toEqual(["button", "pwa-improve", "item", IMPROVE_OPENS, "dialog"]);
        expect(row.kids.map((kid) => [(kid as Made).attrs.class, (kid as Made).kids.map((inner) => (typeof inner === "string" ? inner : inner.tag))])).toEqual([
            ["tri-box", ["triangle"]],
            ["name", ["Improve your experience"]],
            ["grow", []],
            ["dim", ["›"]],
        ]);
    });
});
