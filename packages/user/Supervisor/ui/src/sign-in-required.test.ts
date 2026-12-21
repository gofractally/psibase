// "THIS DEVICE CANNOT ACT FOR THE ACCOUNT", as the supervisor's frame says it to the page above it
// (guest-session.ts `requestSignIn`; gofractally/psibase#2905).
//
// The frame cannot move the tab. Where its signing step finds the account's vault locked, or no key the network
// takes, or the node refuses one of its requests for want of a session, it says so to its parent, which can: the
// legacy `Supervisor` class of the page library under a legacy page, and Home's own page under every other
// (Home `ui/src/sign-in-again.ts`, which hears it only from the frame Home made, at this origin).
//
// WHAT THIS HOLDS: what is posted, to whom, and that it is posted FOR EACH FAILURE. That the signing step calls
// it, once, for a locked vault and for a missing key, with the vault's request where there is one, and not for a
// transaction nobody pressed for: host-submit.test.ts. What the page whose press failed is answered:
// host/host-sign-in-again.test.ts.
import { afterEach, describe, expect, it, vi } from "vitest";

import { requestSignIn } from "./guest-session";
import { wasmFromUrl } from "./utils";

const SAID = "PSIBASE_SIGN_IN_REQUIRED";

/** The page above this frame: what it is posted, each with the origin it is posted at. */
const above = () => {
    const posted: unknown[][] = [];
    vi.spyOn(window, "parent", "get").mockReturnValue({ postMessage: (...said: unknown[]) => void posted.push(said) } as unknown as Window);
    return posted;
};

afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

describe("the supervisor's frame says that this device cannot act for the account", () => {
    it("THE VAULT IS LOCKED (the signing step says it with nothing): its type and no other field, to the page above, whatever that page's origin", () => {
        const posted = above();
        requestSignIn();
        expect(posted).toEqual([[{ type: SAID }, "*"]]);
    });

    it("NO KEY THE NETWORK TAKES, in a browser that keeps the vault apart under these pages: the vault's request goes with it, as it came", () => {
        const posted = above();
        requestSignIn("rq.A_b~c-9");
        expect(posted).toEqual([[{ type: SAID, enter: "rq.A_b~c-9" }, "*"]]);
    });

    it("NO SESSION: a file of the supervisor's that the node refuses (401) is said the same way, and the download fails as before", async () => {
        const posted = above();
        vi.stubGlobal("fetch", async () => ({ status: 401, ok: false, headers: new Headers(), arrayBuffer: async () => new ArrayBuffer(0) }));
        await expect(wasmFromUrl("https://tokens.psibase.localhost/plugin.wasm")).rejects.toThrow();
        expect(posted).toEqual([[{ type: SAID }, "*"]]);
    });

    it("FOR EACH FAILURE, not once for the frame's life: a page that heard the first and did not leave is told of the next", () => {
        const posted = above();
        requestSignIn();
        requestSignIn("rq-2");
        requestSignIn();
        expect(posted).toEqual([[{ type: SAID }, "*"], [{ type: SAID, enter: "rq-2" }, "*"], [{ type: SAID }, "*"]]);
    });

    it("a page of the supervisor's own at the top of its tab has no page above it: nothing is posted, to itself either", () => {
        const own = vi.spyOn(window, "postMessage");
        requestSignIn("rq");
        expect(own).not.toHaveBeenCalled();
    });
});
