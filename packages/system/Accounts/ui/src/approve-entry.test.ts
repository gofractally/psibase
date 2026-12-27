// THE APPROVAL PAGE'S ENTRY (approve-main.ts), loaded as a browser loads it at its address: the entry itself, the
// LIVE hooks, and the node's library's own account and dock parts (account.ts, dock.ts, rpc.ts as they are). Only
// the plugin is answered here, in the plugin's own bytes (src/fixtures); and what would take the tab away is
// written down in place of being done: the hand-over to Home, and the library's two rounds to the sign-in page.
//
//   at the top of a tab   it stays: the page is drawn there, and the tab is not handed to Home;
//   in a frame            it asks its parent for the word of this load and answers it with ONE hello: what Home's
//                         window waits for before it draws a framed page (a page that does not say it in time gets
//                         "could not show its question here").
//
// Each test was seen to fail from a fault planted in approve-main.ts or hooks-live.ts (listed in the commit that
// added it).
import fs from "node:fs";
import path from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";

const ADDRESS = "https://accounts.psinet.example/approve.html?request=p1&user=alice";
const HOME = "https://home.psinet.example";

type LiveItem = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };
type State = { status: string; user: string; reason: string };
type Said = { dock?: number; type?: string; word?: string; path?: string };

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "fixtures", `${name}.bin`)));
const at = (testid: string) => document.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const words = (testid: string) => at(testid)?.textContent ?? null;
const whole = window as unknown as { parent: unknown; top: unknown; __psibaseDock?: unknown; happyDOM: { setURL(url: string): void } };

/** The window above this one, as a frame has one: what is posted to it is written down. */
const above = () => {
    const posted: [Said, string][] = [];
    const parent = { postMessage: (message: Said, to: string) => void posted.push([message, to]) };
    whole.parent = parent;
    whole.top = parent;
    /** As the browser hands over what that window posts: from it, and from Home's origin. */
    const says = (data: object) => window.dispatchEvent(new MessageEvent("message", { data, origin: HOME, source: parent as unknown as Window }));
    return { posted, says };
};

/**
 * The entry, loaded afresh at the page's address, with `user` signed in ("": nobody). What it asks of the plugin, of
 * Home's hand-over and of the library's two rounds to the sign-in page (which would take the tab away) is written down.
 */
const load = async (user = "alice") => {
    vi.resetModules();
    delete whole.__psibaseDock;
    whole.happyDOM.setURL(ADDRESS);
    document.body.innerHTML = '<main id="page" class="approve"></main>';
    const lib = { handedOver: 0, opened: [] as { query: Uint8Array; onItem: (item: LiveItem) => void }[], calls: [] as unknown[][], rounds: [] as string[] };
    const state: State = { status: "live", user, reason: "" };
    vi.doMock("@psibase/common-lib", async () => {
        const { dock, ownsTab } = await import("../../../../user/CommonApi/common/packages/common-lib/src/dock");
        const { account } = await import("../../../../user/CommonApi/common/packages/common-lib/src/account");
        const { siblingUrl } = await import("../../../../user/CommonApi/common/packages/common-lib/src/rpc");
        return {
            // (The library's own object behind these two: nothing of it is read here, so nothing of it asks a node.)
            account: Object.create(account, {
                signIn: { value: async () => void lib.rounds.push("sign in") },
                switchTo: { value: async () => void lib.rounds.push("choose the account") },
            }),
            dock,
            ownsTab,
            siblingUrl,
            // (At an app's own address, at the top, the library answers "leaving" and takes the tab to Home.)
            onlyInHome: () => {
                lib.handedOver += 1;
                return true;
            },
            clientPlugin: () => ({
                state: () => state,
                onState: (handler: (state: State) => void) => {
                    handler(state);
                    return () => undefined;
                },
                onSession: () => () => undefined,
                live: (query: Uint8Array, onItem: (item: LiveItem) => void) => {
                    lib.opened.push({ query, onItem });
                    return () => undefined;
                },
                call: async (...args: unknown[]) => void lib.calls.push(args),
            }),
        };
    });
    await import("./approve-main");
    /** The plugin answers the page's one query with the request of the fixture: workshop asks to publish alice's pages. */
    const answer = () => lib.opened[0].onItem({ block: 0, pending: false, followed: true, answer: fixture("request.pages.answer") });
    return { lib, answer };
};

const own = { parent: whole.parent, top: whole.top };
afterEach(() => {
    whole.parent = own.parent;
    whole.top = own.top;
    vi.doUnmock("@psibase/common-lib");
});

describe("the approval page's entry at the top of a tab", () => {
    it("stays at its own address: the tab is not handed to Home, the plugin is asked for the request the address names, and its question is drawn", async () => {
        const { lib, answer } = await load();
        const asked = lib.opened.map((one) => [...one.query]);
        answer();
        expect([lib.handedOver, asked, words("request-question")]).toEqual([0, [[...fixture("request.request")]], "Allow workshop to publish the pages of alice?"]);
    });

    it("Allow is the plugin's call with the request's id, and the way back is the asking app's own site as the library addresses it", async () => {
        const { lib, answer } = await load();
        answer();
        at("request-allow")!.click();
        await vi.waitFor(() => expect(words("approve-title")).toBe("Allowed"));
        expect([lib.calls, words("approve-words"), words("approve-way"), at("approve-way")?.getAttribute("href")]).toEqual([
            [["answer_request", { id: "p1", allow: true, always: false }]],
            "Go back to @workshop and try again.",
            "Back to @workshop",
            "https://workshop.psinet.example/",
        ]);
    });

    it("nobody is signed in: the press is the library's sign-in round, and the plugin is asked nothing", async () => {
        const { lib } = await load("");
        at("approve-way")!.click();
        expect([words("approve-title"), lib.rounds, lib.opened.length]).toEqual(["Sign in to answer this", ["sign in"], 0]);
    });

    it("signed in as another account than the address names: the press is the library's choice of account", async () => {
        const { lib } = await load("bob");
        at("approve-way")!.click();
        expect([words("approve-title"), lib.rounds, lib.opened.length]).toEqual(["This request was made as another account", ["choose the account"], 0]);
    });
});

describe("the approval page's entry in a frame", () => {
    it("asks the window above, at Home's origin, for the word of this load as it is loaded, and answers the word with ONE hello that carries it and the address the page loaded with", async () => {
        const { posted, says } = above();
        await load();
        const first = posted.map(([said, to]) => [said.type, to]);
        says({ dock: 1, type: "word", word: "w1" });
        // (Home's answer to the hello: who is signed in. The library's wait for it ends here.)
        says({ dock: 1, type: "hello", account: "alice", supervisor: true });
        expect([first, posted.filter(([said]) => said.type === "ask-word" || said.type === "hello")]).toEqual([
            [["ask-word", HOME]],
            [
                [{ dock: 1, type: "ask-word" }, HOME],
                [{ dock: 1, type: "hello", word: "w1", path: "/approve.html?request=p1&user=alice" }, HOME],
            ],
        ]);
    });

    it("draws the question there too, and once the answer is taken it offers no way on: a frame moves no tab", async () => {
        above();
        const { answer } = await load();
        answer();
        const question = words("request-question");
        at("request-allow")!.click();
        await vi.waitFor(() => expect(words("approve-title")).toBe("Allowed"));
        expect([question, words("approve-words"), at("approve-way")]).toEqual(["Allow workshop to publish the pages of alice?", null, null]);
    });
});
