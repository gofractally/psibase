// THE DOCK'S `key-rows` AT THE SUPERVISOR'S FRAME (frame.ts `handle`), with a person signed in to the dock: the row a
// request names is handed to the reader of the rows WITH WHAT IT SHOWED, and a press that failed is answered under
// its code: `changed` where it was refused because the list changed, `not-known` where a Remove's outcome is not
// known, `hold-stands` where its hold could not be taken back, `refused-unread` where the node refused a Remove and
// its row could not then be read. (What a press does and when it is refused, and who may ask at all:
// publish-roots.test.ts.)
import { CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import type { Channel } from "./host";
import { HoldStands, type KeyRow, ListChanged, OutcomeUnknown, type PressedRow, RefusedUnread } from "./publish-roots";

vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        attach(_channel: Channel) {}
        detach() {}
        notBelow() {}
        end() {}
    },
}));
// WHO IS SIGNED IN is the key store's record: here the dock is entered as alice.
vi.mock("./session-reader", async (original) => ({
    ...(await original<typeof import("./session-reader")>()),
    readSession: async () => ({ ok: true, session: { user: "alice", accounts: ["alice"] }, names: undefined }),
}));

const NETWORK = "net.example:8443";
const DOCK = `https://home.${NETWORK}`;
const ROWS: KeyRow[] = [{ app: "chat", kind: 2 }];
const turns = () => new Promise((r) => setTimeout(r, 20));
const until = async (there: () => boolean) => {
    for (let i = 0; i < 250 && !there(); ++i) await turns();
};

/** What the frame posted to the dock's top window (this frame's parent and top: here, the test's own window). */
const toDock: { message: any; to: string }[] = [];
/** The frame's answers to the `key-rows` request `id`. */
const answers = (id: number) => toDock.map((g) => g.message.payload).filter((p) => p?.kind === "key-rows" && p.id === id);
/** What the frame's reader of the rows was called with (all but the token), and what it answers. */
const calls: { account: string; row: PressedRow | undefined; press: boolean; marked: boolean }[] = [];
let answer: () => Promise<KeyRow[]>;
let handle: (event: MessageEvent) => void;
/** A message from the dock's top page on its own channel. */
const dock = (more: object) => handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel: "dock", ...more }, origin: DOCK, source: window } as unknown as MessageEvent);

beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html?host=frame`);
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    vi.spyOn(window, "postMessage").mockImplementation(((message: unknown, to: string) => void toDock.push({ message, to })) as never);
    const { createClientPluginHost } = await import("./frame");
    answer = async () => ROWS;
    handle = createClientPluginHost(
        {
            identity: async () => ({ user: undefined, token: undefined }),
            submit: async () => ({ block: 0, floor: 0 }),
            keyRows: async (account, _token, row, press, marked) => (calls.push({ account, row, press, marked }), answer()),
        },
        Promise.resolve("c0ffee"),
    ).handle;
    // THE DOCK'S OWN CHANNEL, AND ITS PAGE ON ITS HOST AS alice: only then is a request about alice's keys taken, so
    // the rows are asked for until they are answered.
    dock({ action: "open" });
    const said = () => toDock.map((g) => g.message.payload).filter((p) => p?.kind === "key-rows");
    let asked = 0;
    for (; asked < 250 && !said().some((p) => p.ok === true); ++asked) {
        dock({ action: "key-rows", id: 900 + asked, as: "alice", press: false });
        await turns();
    }
    // (Each of them is answered before a case starts, so that none of their calls falls into a case.)
    await until(() => said().length === asked);
});
beforeEach(() => {
    toDock.length = 0;
    calls.length = 0;
    answer = async () => ROWS;
});

describe("the dock's `key-rows` at the supervisor's frame", () => {
    const REQUESTS: [string, object, PressedRow | undefined, boolean][] = [
        ["a press on a row that showed a key", { remove: "chat", shown: 2, press: true }, { app: "chat", shown: 2, other: false }, true],
        ["a press on a removed app's row", { remove: "chat", shown: 0, press: true }, { app: "chat", shown: 0, other: false }, true],
        ["a press on a row shown as holding another passkey's key", { remove: "chat", shown: 1, other: true, press: true }, { app: "chat", shown: 1, other: true }, true],
        ["a press that says nothing of what its row showed", { remove: "chat", press: true }, { app: "chat", shown: undefined, other: false }, true],
        ["the panel's read, which names no row", { press: false }, undefined, false],
    ];
    it.each(REQUESTS)("THE ROW A REQUEST NAMES IS HANDED ON WITH WHAT IT SHOWED (%s), and the rows answered go to the dock", async (_which, more, row, press) => {
        dock({ action: "key-rows", id: 1, as: "alice", ...more });
        await until(() => answers(1).length > 0);
        expect(calls).toStrictEqual([{ account: "alice", row, press, marked: false }]);
        expect(answers(1)).toEqual([{ kind: "key-rows", id: 1, ok: true, rows: ROWS }]);
    });

    it.each([
        ["refused because the list changed: the code `changed`, and the one sentence as it is", () => new ListChanged(), { code: "changed", message: "The list changed; look again." }],
        ["any other failure: `unavailable`, in its own words", () => new Error("chain: refused"), { code: "unavailable", message: "chain: refused" }],
        ["a Remove whose outcome is not known: `not-known`", () => new OutcomeUnknown("chain: the node answered 502"), { code: "not-known", message: "chain: the node answered 502" }],
        ["a Remove that failed and whose hold could not be taken back: `hold-stands`, in the words the Remove failed with", () => new HoldStands(new Error("chain: refused"), new Error("the tables of this test could not be read")), { code: "hold-stands", message: "chain: refused" }],
        [
            "a Remove the node refused, whose row could not then be read: `refused-unread`, in the words the node refused with",
            () => new RefusedUnread(new Error("chain: transaction has expired"), new Error("the directory of this test did not answer")),
            { code: "refused-unread", message: "chain: transaction has expired" },
        ],
    ])("A PRESS THAT FAILED IS ANSWERED UNDER ITS CODE (%s)", async (_which, failure, told) => {
        // (What a failure carries as its cause goes to the console: not into this run's output.)
        const debug = vi.spyOn(console, "debug").mockImplementation(() => undefined);
        try {
            answer = () => Promise.reject(failure());
            dock({ action: "key-rows", id: 2, as: "alice", remove: "chat", shown: 0, press: true });
            await until(() => answers(2).length > 0);
            expect(answers(2)).toEqual([{ kind: "key-rows", id: 2, ok: false, ...told }]);
        } finally {
            debug.mockRestore();
        }
    });
});
