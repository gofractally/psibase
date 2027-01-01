// The page's two live queries against WHAT THE PLUGIN SAYS: the request bytes the page's prepared queries make are
// the very bytes the plugin's own tests make from the same text, and the answers read here are bytes the plugin
// wrote in those tests (src/fixtures, kept by client-plugin/tests/schema.rs). The node's library is answered here.
import fs from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Asking, AskingPages, Live, TrustedApp, TrustedPages, Waiting } from "./hooks";
import { noPagesNote, noPagesQuestion, pagesAlways, pagesNote, pagesQuestion } from "./hooks-dummy";

type LiveItem = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };
type State = { status: string; user: string; reason: string };
const lib = vi.hoisted(() => {
    const opened: { query: Uint8Array; onItem: (item: { block: number; pending: boolean; followed: boolean; answer: Uint8Array }) => void; onEnd?: (error?: string) => void; stopped: boolean }[] = [];
    const stateHandlers = new Set<(state: { status: string; user: string; reason: string }) => void>();
    const sessionHandlers = new Set<(state: { status: string; user: string; reason: string }) => void>();
    return { opened, stateHandlers, sessionHandlers, state: { status: "live", user: "alice", reason: "" } };
});
vi.mock("@psibase/common-lib", () => ({
    clientPlugin: () => ({
        state: () => lib.state,
        onState: (handler: (state: State) => void) => {
            lib.stateHandlers.add(handler);
            handler(lib.state);
            return () => void lib.stateHandlers.delete(handler);
        },
        onSession: (handler: (state: State) => void) => {
            lib.sessionHandlers.add(handler);
            return () => void lib.sessionHandlers.delete(handler);
        },
        live: (query: Uint8Array, onItem: (item: LiveItem) => void, onEnd?: (error?: string) => void) => {
            const one = { query, onItem, onEnd, stopped: false };
            lib.opened.push(one);
            return () => void (one.stopped = true);
        },
    }),
}));

import { hooks } from "./hooks-live";
import { watchPageRequests, watchRequest, watchRequests, watchTrusted, watchTrustedPages } from "./plugin-live";

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "fixtures", `${name}.bin`)));
const setState = (state: State, session = false) => {
    lib.state = state;
    for (const handler of [...(session ? lib.sessionHandlers : lib.stateHandlers)]) handler(state);
};
const heard = <T>() => {
    const items: Live<T>[] = [];
    return { items, onItem: (item: Live<T>) => void items.push(item) };
};
const item = (name: string, more: Partial<LiveItem> = {}): LiveItem => ({ block: 0, pending: false, followed: true, answer: fixture(name), ...more });

beforeEach(() => {
    lib.opened.length = 0;
    lib.stateHandlers.clear();
    lib.sessionHandlers.clear();
    lib.state = { status: "live", user: "alice", reason: "" };
});

describe("the page's live queries of the accounts plugin", () => {
    it("ask in the plugin's own bytes: what the build prepared is what the plugin's tests prepare from the same text", () => {
        watchRequests(() => {});
        watchTrusted(() => {});
        expect(lib.opened.map((o) => [...o.query])).toEqual([[...fixture("requests.request")], [...fixture("trusted.request")]]);
    });

    it("the requests that wait are read from the plugin's answer, in its order, with its words; none is an answer too", () => {
        const { items, onItem } = heard<Asking[]>();
        watchRequests(onItem);
        lib.opened[0].onItem(item("requests.two.answer"));
        lib.opened[0].onItem(item("requests.none.answer"));
        expect(items).toEqual([
            {
                pending: false,
                followed: true,
                data: [
                    { id: "r1", app: "appstore", account: "alice", codeHash: "ab12".repeat(16), size: 48231, question: "Allow appstore to replace the program of alice?", always: "Always trust appstore for this", askedAt: 1_750_000_000 },
                    { id: "r2", app: "shop", account: "alice", codeHash: "ab12".repeat(16), size: 48231, question: "Allow shop to replace the program of alice?", always: "Always trust shop for this", askedAt: 1_750_000_060 },
                ],
            },
            { pending: false, followed: true, data: [] },
        ]);
    });

    it("the trusted apps are read from the plugin's answer", () => {
        const { items, onItem } = heard<TrustedApp[]>();
        watchTrusted(onItem);
        lib.opened[0].onItem(item("trusted.one.answer"));
        expect(items).toEqual([{ pending: false, followed: true, data: [{ account: "alice", app: "workshop", since: 1_740_000_000 }] }]);
    });

    it("the two queries about an account's pages ask in the plugin's own bytes too", () => {
        watchPageRequests(() => {});
        watchTrustedPages(() => {});
        expect(lib.opened.map((o) => [...o.query])).toEqual([[...fixture("page-requests.request")], [...fixture("trusted-pages.request")]]);
    });

    it("the requests about pages are read from the plugin's answer, in its order: its words and the folder's id, and neither a box nor a folder for taking pages down", () => {
        const { items, onItem } = heard<AskingPages[]>();
        watchPageRequests(onItem);
        lib.opened[0].onItem(item("page-requests.two.answer"));
        expect(items).toEqual([
            {
                pending: false,
                followed: true,
                data: [
                    {
                        id: "p1",
                        app: "workshop",
                        account: "alice",
                        question: "Allow workshop to publish the pages of alice?",
                        note: "Everyone who opens alice gets these pages.",
                        always: "Always trust workshop to publish the pages of alice",
                        folderId: "bafybeiarceirceirceirceirceirceirceirceirceirceirceirceirce",
                        askedAt: 1_750_000_030,
                    },
                    { id: "p2", app: "shop", account: "alice", question: "Allow shop to take down the pages of alice?", note: "alice will have no pages.", always: "", folderId: "", askedAt: 1_750_000_090 },
                ],
            },
        ]);
    });

    it("the apps trusted to publish are read from the plugin's answer, each with its kind", () => {
        const { items, onItem } = heard<TrustedPages[]>();
        watchTrustedPages(onItem);
        lib.opened[0].onItem(item("trusted-pages.one.answer"));
        expect(items).toEqual([{ pending: false, followed: true, data: [{ account: "alice", app: "workshop", kind: 1, since: 1_740_000_500 }] }]);
    });

    it("the dummy says what the plugin says about pages: its questions, its lines and its box are the words of the plugin's answer", () => {
        const { items, onItem } = heard<AskingPages[]>();
        watchPageRequests(onItem);
        lib.opened[0].onItem(item("page-requests.two.answer"));
        const [publish, down] = items[0].data!;
        expect([pagesQuestion("workshop", "alice"), pagesNote("alice"), pagesAlways("workshop", "alice"), noPagesQuestion("shop", "alice"), noPagesNote("alice")]).toEqual([publish.question, publish.note, publish.always, down.question, down.note]);
    });

    it("whether it is followed, and whether something of it waits, is the item's word and is handed on as it is", () => {
        const { items, onItem } = heard<TrustedApp[]>();
        watchTrusted(onItem);
        lib.opened[0].onItem(item("trusted.one.answer", { followed: false }));
        lib.opened[0].onItem(item("trusted.one.answer", { pending: true }));
        expect(items.map((one) => [one.followed, one.pending])).toEqual([
            [false, false],
            [true, true],
        ]);
    });

    it("an answer that has no rows says why, in words; bytes that are no answer are an error and not an empty list", () => {
        const { items, onItem } = heard<Asking[]>();
        watchRequests(onItem);
        lib.opened[0].onItem(item("requests.nobody.answer"));
        lib.opened[0].onItem({ block: 0, pending: false, followed: true, answer: new Uint8Array([9, 9, 9]) });
        expect(items[0]).toEqual({ pending: false, followed: true, error: "Sign in first." });
        expect([items[1].data, typeof items[1].error]).toEqual([undefined, "string"]);
    });

    it("says in words that it ended, and that nothing is followed any more", () => {
        const { items, onItem } = heard<Asking[]>();
        watchRequests(onItem);
        lib.opened[0].onEnd!("not-signed-in");
        expect(items).toEqual([{ pending: false, followed: false, error: "Sign in first." }]);
    });

    it("a watch is open only while somebody is signed in, and is opened anew for another account", () => {
        lib.state = { status: "starting", user: "", reason: "" };
        const stop = watchRequests(() => {});
        expect(lib.opened.length).toBe(0);
        setState({ status: "live", user: "alice", reason: "" });
        expect(lib.opened.length).toBe(1);
        setState({ status: "live", user: "bob", reason: "" });
        expect([lib.opened.length, lib.opened[0].stopped]).toEqual([2, true]);
        setState({ status: "live", user: "bob", reason: "" }, true);
        expect([lib.opened.length, lib.opened[1].stopped]).toEqual([3, true]);
        stop();
        expect(lib.opened[2].stopped).toBe(true);
        setState({ status: "live", user: "carol", reason: "" });
        expect(lib.opened.length).toBe(3);
    });
});

// (The bytes of these are kept by the plugin's test of the same query text, with the id "p1":
// client-plugin/tests/live.rs, `the_approval_pages_query_of_one_request_by_its_id_is_the_answers_its_tests_read`.)
describe("the approval page's one live query: a request by its id", () => {
    const FOLDER_ID = "bafybeiarceirceirceirceirceirceirceirceirceirceirceirceirce";

    it("asks in the plugin's own bytes, the id in them as the query's value", () => {
        watchRequest("p1", () => {});
        expect(lib.opened.map((o) => [...o.query])).toEqual([[...fixture("request.request")]]);
    });

    it("a request to publish pages is read from the plugin's answer as one about pages: its words, the folder's id, when it was asked", () => {
        const { items, onItem } = heard<Waiting | null>();
        watchRequest("p1", onItem);
        lib.opened[0].onItem(item("request.pages.answer"));
        expect(items).toEqual([
            {
                pending: false,
                followed: true,
                data: {
                    about: "pages",
                    request: {
                        id: "p1",
                        app: "workshop",
                        account: "alice",
                        question: "Allow workshop to publish the pages of alice?",
                        note: "Everyone who opens alice gets these pages.",
                        always: "Always trust workshop to publish the pages of alice",
                        folderId: FOLDER_ID,
                        askedAt: 1_750_000_030,
                    },
                },
            },
        ]);
    });

    it("a request to take pages down is one about pages too, with neither a box nor a folder", () => {
        const { items, onItem } = heard<Waiting | null>();
        watchRequest("p2", onItem);
        lib.opened[0].onItem(item("request.take-down.answer"));
        expect(items).toEqual([
            { pending: false, followed: true, data: { about: "pages", request: { id: "p2", app: "shop", account: "alice", question: "Allow shop to take down the pages of alice?", note: "alice will have no pages.", always: "", folderId: "", askedAt: 1_750_000_090 } } },
        ]);
    });

    it("a request about a program is read as one about a program: the hash and the size stated", () => {
        const { items, onItem } = heard<Waiting | null>();
        watchRequest("r2", onItem);
        lib.opened[0].onItem(item("request.program.answer"));
        expect(items).toEqual([
            {
                pending: false,
                followed: true,
                data: { about: "program", request: { id: "r2", app: "shop", account: "alice", codeHash: "ab12".repeat(16), size: 48231, question: "Allow shop to replace the program of alice?", always: "Always trust shop for this", askedAt: 1_750_000_060 } },
            },
        ]);
    });

    it("no request under the id is an answer, not an error: nothing waits", () => {
        const { items, onItem } = heard<Waiting | null>();
        watchRequest("gone", onItem);
        lib.opened[0].onItem(item("request.none.answer"));
        expect(items).toEqual([{ pending: false, followed: true, data: null }]);
    });

    it("an answer that failed says why, in words, and is not 'nothing waits'", () => {
        const { items, onItem } = heard<Waiting | null>();
        watchRequest("p1", onItem);
        lib.opened[0].onItem(item("request.nobody.answer"));
        expect(items).toEqual([{ pending: false, followed: true, error: "Sign in first." }]);
    });
});

// The host's state "not live" comes with its reason in words, or with none. The host's sentences for a hold have a
// colon of their own, so the page puts a reason in brackets after its own words, and says its own words alone where
// the host gives none.
describe("what the page says while the host says that it is not live", () => {
    it("WHAT IS SHOWN IS NOT BEING KEPT CURRENT, with the host's reason in brackets: each of the host's two sentences for a hold as it is; and with nothing after it where the host gives no reason (an empty one, or none at all)", () => {
        const said = (state: State) => {
            lib.state = state;
            return hooks.session().notice;
        };
        expect([
            said({ status: "not live", user: "alice", reason: "updates are on hold: act here after a short wait" }),
            said({ status: "not live", user: "alice", reason: "updates are on hold: they were asked for again and again with no action here in between; act here after a short wait" }),
            said({ status: "not live", user: "alice", reason: "" }),
            said({ status: "not live", user: "alice" } as State),
        ]).toEqual([
            "What is shown is not being kept current (updates are on hold: act here after a short wait).",
            "What is shown is not being kept current (updates are on hold: they were asked for again and again with no action here in between; act here after a short wait).",
            "What is shown is not being kept current.",
            "What is shown is not being kept current.",
        ]);
    });
});
