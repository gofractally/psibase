// WHOSE SIGN-OUT A PAGE'S `sign-out` IS, AT THE SUPERVISOR'S FRAME (frame.ts `handle`): the app's of the ORIGIN of the
// window that posted, as the browser gave it, and nothing the message says. What the dock's sign-out does beyond the
// dock (./sign-out.ts: the person's, at every app) hangs on that one word: no page but the dock's can have it done.
// (The host here is a stand-in; what is done with the origin: sign-out.test.ts, sign-out-person.test.ts.)
import { CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";
import { beforeAll, describe, expect, it, vi } from "vitest";

vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        attach() {}
        detach() {}
        call() {}
        notBelow() {}
        end() {}
    },
}));

const NETWORK = "net.example:8443";
const turns = () => new Promise((r) => setTimeout(r, 20));
const until = async (there: () => boolean) => {
    for (let i = 0; i < 250 && !there(); ++i) await turns();
};

const pageWindow = () => {
    const got: { message: any; to: string }[] = [];
    return { got, window: { postMessage: (message: unknown, to: string) => void got.push({ message, to }) } as unknown as Window };
};

/** The origins the frame's sign-out was asked for, in the order asked. */
const asked: string[] = [];
let handle: (event: MessageEvent) => void;
beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html?host=frame`);
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    const { createClientPluginHost } = await import("./frame");
    const frame = createClientPluginHost(
        { identity: async () => ({ user: undefined, token: undefined }), submit: async () => ({ block: 0, floor: 0 }), signOut: async (origin: string) => (asked.push(origin), true) },
        Promise.resolve("c0ffee"),
    );
    handle = frame.handle;
});
const post = (origin: string, source: Window, more: object) => handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel: "c", ...more }, origin, source } as unknown as MessageEvent);
const answers = (page: ReturnType<typeof pageWindow>) => page.got.filter((g) => g.message.payload?.kind === "sign-out");

describe("a page's `sign-out` at the supervisor's frame (frame.ts)", () => {
    it("IS FOR THE APP OF THE ORIGIN THAT POSTED, WHATEVER THE MESSAGE NAMES: a page of another app that names the dock, its origin or an account is answered for its own app", async () => {
        const chat = pageWindow();
        const origin = `https://chat.${NETWORK}`;
        post(origin, chat.window, { action: "open" });
        await turns();
        post(origin, chat.window, { action: "sign-out", id: 9, app: "home", origin: `https://home.${NETWORK}`, service: "home", view: "home", account: "alice", user: "alice" });
        await until(() => answers(chat).length > 0);
        expect(asked).toEqual([origin]);
        expect(answers(chat)).toHaveLength(1);
        expect(answers(chat)[0].message.payload).toEqual({ kind: "sign-out", id: 9, done: true });
        // (And the answer goes to that origin and no other.)
        expect(answers(chat)[0].to).toBe(origin);
    });

    it("nothing is done for a window that did not open the channel, nor for an origin that is not this network's", async () => {
        asked.length = 0;
        const files = pageWindow();
        const origin = `https://files.${NETWORK}`;
        post(origin, files.window, { action: "open" });
        await turns();
        // (Another window of the same origin, on the channel the first one opened.)
        const other = pageWindow();
        post(origin, other.window, { action: "sign-out", id: 4 });
        // (A page of another network that names itself the dock; and one of another scheme.)
        for (const foreign of ["https://home.evil.example:8443", `http://home.${NETWORK}`, `https://home.${NETWORK}.evil.example`]) {
            const page = pageWindow();
            post(foreign, page.window, { action: "open" });
            await turns();
            post(foreign, page.window, { action: "sign-out", id: 5 });
        }
        await turns();
        await turns();
        expect(asked).toEqual([]);
        expect(answers(other)).toEqual([]);
        // (The window that did open it is answered as before.)
        post(origin, files.window, { action: "sign-out", id: 6 });
        await until(() => answers(files).length > 0);
        expect(asked).toEqual([origin]);
    });
});
