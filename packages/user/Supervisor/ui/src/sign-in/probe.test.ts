// THE SIGNED-IN PAGE, RUN (./probe.ts is a page's script: it answers as it loads). Each case is one load of it in a
// frame: this window with another window above it, which takes what is posted and the one origin each post was
// addressed to. What the browser then does with a post addressed to an origin the window above is not of (it hands it
// to nobody) is the browser's, and is not held here.
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const NETWORK = "net.example";
const at = (app: string) => `https://${app}.${NETWORK}`;
const happy = (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM;
const was = window.location.href;
const parent = Object.getOwnPropertyDescriptor(window, "parent");
const top = Object.getOwnPropertyDescriptor(window, "top");
const above = Object.getOwnPropertyDescriptor(window.location, "ancestorOrigins");

/** One load of the page under a window. `ancestors`: what the browser lists above this frame (undefined: a browser that lists none). Answers the posts it made. */
const load = async (ancestors: string[] | undefined) => {
    const posted: { to: string; data: unknown }[] = [];
    const page = { postMessage: (data: unknown, to: string) => void posted.push({ to, data }) };
    Object.defineProperty(window, "parent", { configurable: true, value: page });
    Object.defineProperty(window, "top", { configurable: true, value: page });
    Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: ancestors });
    vi.resetModules();
    await import("./probe");
    return posted;
};

beforeAll(() => happy.setURL(`${at("supervisor")}/signed-in.html`));
afterAll(() => {
    if (parent) Object.defineProperty(window, "parent", parent);
    else delete (window as unknown as { parent?: unknown }).parent;
    if (top) Object.defineProperty(window, "top", top);
    else delete (window as unknown as { top?: unknown }).top;
    if (above) Object.defineProperty(window.location, "ancestorOrigins", above);
    else delete (window.location as unknown as { ancestorOrigins?: unknown }).ancestorOrigins;
    happy.setURL(was);
    vi.resetModules();
});

// gofractally/psibase#3405. The front page (`www`) was one of the askers and never asked.
describe("whom the signed-in page answers", () => {
    it("A WINDOW OF THE FRONT PAGE'S ORIGIN THAT FRAMES IT IS ANSWERED NOTHING", async () => {
        expect(await load([at("www")])).toEqual([]);
    });

    it("a browser that lists no ancestors: ONE post, addressed to the dock's origin, and none to the front page's", async () => {
        expect((await load(undefined)).map((post) => post.to)).toEqual([at("home")]);
    });

    it("the dock that frames it is answered at the dock's own origin, and at no wider one", async () => {
        expect((await load([at("home")])).map((post) => post.to)).toEqual([at("home")]);
    });
});

// gofractally/psibase#3405. THE STATE AFTER THE INSTALLED APP WAS ENDED AND STARTED AGAIN: this browser is signed in by
// the sign-in pages' mark (a cookie), the frame is kept apart from their storage, and the frame's own storage is new:
// nothing is kept under the record's name. What says "the dock was left" there is the standing note (../left-list.ts),
// a cookie too, and the page hands its word to the rule (./probe-answer.ts). The cookies are kept by a jar of this
// file's (one browser's): each line's name and value, a name written with `Max-Age=0` removed.
describe("what the signed-in page answers the dock that frames it, kept apart, with nothing under the record's name", () => {
    const jar = new Map<string, string>();
    beforeAll(() => {
        Object.defineProperty(document, "cookie", {
            configurable: true,
            get: () => [...jar].map(([name, value]) => `${name}=${value}`).join("; "),
            set: (line: string) => {
                const [pair, ...attributes] = line.split("; ");
                const cut = pair.indexOf("=");
                if (attributes.includes("Max-Age=0")) jar.delete(pair.slice(0, cut));
                else jar.set(pair.slice(0, cut), pair.slice(cut + 1));
            },
        });
    });
    afterAll(() => {
        delete (document as unknown as { cookie?: string }).cookie;
        window.localStorage.clear();
    });
    /** A sign-in page of this host said that this browser knows an account (../signed-mark.ts), in a storage this frame does not see. */
    beforeEach(async () => {
        jar.clear();
        vi.resetModules();
        (await import("../signed-mark")).markSigned(true);
        window.localStorage.clear();
    });

    it("THE DOCK IS NOTED AS LEFT: NO", async () => {
        (await import("../left-list")).noteAskerLeft("home");
        expect(await load([at("home")])).toEqual([{ to: at("home"), data: { type: "PSIBASE_SIGNED_IN", signedIn: false } }]);
    });

    it("nothing is noted: YES, as before. A signed-in browser is entered quietly", async () => {
        expect(await load([at("home")])).toEqual([{ to: at("home"), data: { type: "PSIBASE_SIGNED_IN", signedIn: true } }]);
    });
});
