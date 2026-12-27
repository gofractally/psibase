// THE SIGNED-IN PAGE, RUN (./probe.ts is a page's script: it answers as it loads). Each case is one load of it in a
// frame: this window with another window above it, which takes what is posted and the one origin each post was
// addressed to. What the browser then does with a post addressed to an origin the window above is not of (it hands it
// to nobody) is the browser's, and is not held here.
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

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
