// WHO THE SIGNED-IN PROBE POSTS TO (./probe.ts, the script of /signed-in.html): the dock, and no page by any other
// name. "This browser is signed in" is something an app must not learn of a visitor who has not chosen an account for
// it, so the answer goes to one exact origin. Which of a list of askers is answered is ./probe-askers.ts's and has
// its own test; WHAT is answered is ./probe-answer.ts's. Held here: the list the page itself has.
//
// The script is run afresh for each case, as a framed page. Every assertion names the fault that turns it red (FAULT).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const ROOT = "net.example";
const at = (app: string) => `https://${app}.${ROOT}`;

/** The probe's script, run as the page framed by `ancestors` (undefined: a browser that lists none): every post it made to its parent, with the origin it named. */
const posts = async (ancestors: string[] | undefined) => {
    vi.resetModules();
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`${at("supervisor")}/signed-in.html`);
    const posted: [unknown, string][] = [];
    vi.stubGlobal("parent", { postMessage: (message: unknown, to: string) => posted.push([message, to]) });
    Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: ancestors });
    await import("./probe");
    return posted;
};

describe("who the signed-in probe posts its answer to", () => {
    beforeEach(() => {
        window.localStorage.clear();
        window.sessionStorage.clear();
    });
    afterEach(() => vi.unstubAllGlobals());

    /** The answer of a browser nobody is signed in on, as it is posted. */
    const NO = { type: "PSIBASE_SIGNED_IN", signedIn: false };

    it("WHERE THE BROWSER LISTS NO ANCESTORS: ONE ANSWER, TO THE DOCK'S ORIGIN", async () => {
        // FAULT (`www` back among the askers): red here, two posts, the first to `www`'s origin. FAULT (no asker at all): red here, no post.
        expect(await posts(undefined)).toEqual([[NO, at("home")]]);
    });

    it("FRAMED BY THE DOCK: ONE ANSWER, TO THE DOCK", async () => {
        // FAULT (no asker at all): red here, no post.
        expect(await posts([at("home")])).toEqual([[NO, at("home")]]);
    });

    it("FRAMED BY A PAGE AT `www.<network>`: NO ANSWER", async () => {
        // FAULT (`www` back among the askers): red here, one post to `www`'s origin.
        expect(await posts([at("www")])).toEqual([]);
    });
});
