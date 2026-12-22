// THE REAL PAGE (live.ts: app.ts on the live hooks, hooks-live.ts) against A PLAYED LIBRARY: the node's library is
// answered here (who is signed in, the plugin's calls and its live query, the sign-in round, the robots' parts), and
// the page is drawn in happy-dom. What the plugin answers the list with are bytes the plugin wrote in its own tests
// (src/fixtures, as plugin-live.test.ts).
import fs from "node:fs";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { imageGuide } from "../../../../../user/CommonApi/common/packages/common-lib/src/image-guide";
import { personCoin } from "../../../../../user/CommonApi/common/packages/common-lib/src/person-coin";
import { ROBOT_PARTS, type RobotParts } from "../../../../../user/CommonApi/common/packages/common-lib/src/robot-parts";

type LiveItem = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };
type State = { status: string; user: string; reason: string };
const lib = vi.hoisted(() => ({
    opened: [] as { query: Uint8Array; onItem: (item: { block: number; pending: boolean; followed: boolean; answer: Uint8Array }) => void; stopped: boolean }[],
    stateHandlers: new Set<(state: { status: string; user: string; reason: string }) => void>(),
    sessionHandlers: new Set<(state: { status: string; user: string; reason: string }) => void>(),
    /** Every call of the plugin: as whom ("": as whoever is there), the method, its arguments. */
    calls: [] as [string, string, unknown][],
    /** The sign-in rounds started, each with the address it was given to come back to (none: the library's own, where the page is). */
    rounds: [] as unknown[],
    /** The plugin's sentence for a name it would refuse. */
    refusals: {} as Record<string, string>,
    /** How often the robots' parts were asked for, and what the library answers then. */
    partsAsked: 0,
    parts: (): Promise<unknown> => new Promise(() => {}),
    state: { status: "live", user: "alice", reason: "" },
}));
vi.mock("@psibase/common-lib", () => ({
    account: {
        signIn: async (to?: unknown) => void lib.rounds.push(to),
        links: { signIn: () => "https://supervisor.example/sign-in.html" },
    },
    siblingUrl: (_base: unknown, app: string, at: string) => `https://${app}.example${at}`,
    robotParts: () => {
        lib.partsAsked++;
        return lib.parts();
    },
    dockOrigin: () => "https://home.example",
    dock: { go: async () => {} },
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
        live: (query: Uint8Array, onItem: (item: LiveItem) => void) => {
            const one = { query, onItem, stopped: false };
            lib.opened.push(one);
            return () => void (one.stopped = true);
        },
        call: async (method: string, args: { name?: string }) => {
            lib.calls.push(["", method, args]);
            if (method === "name_refusal") return lib.refusals[args.name ?? ""] ?? null;
            return { min: 8, max: 24, allowed: "abcdefghijklmnopqrstuvwxyz0123456789-", firstLetter: false, lastHyphen: false, digit: false, reserved: [], doubleHyphen: false };
        },
        callAs: async (as: string, method: string, args: unknown) => {
            lib.calls.push([as, method, args]);
            return method === "create" ? "" : null;
        },
    }),
}));

import { hooks } from "./hooks-live";
import { mountLive } from "./live";
import { CALLED, NAME_IMAGE } from "./making";
import { wordsDrawn } from "./plain-words";

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "fixtures", `${name}.bin`)));
const settle = async () => {
    for (let i = 0; i < 5; i++) await new Promise((done) => setTimeout(done, 0));
};
const go = async (hash: string) => {
    window.location.hash = hash;
    await settle();
};
/** The plugin says who is there, as it does at each change of its state. */
const setState = (state: State) => {
    lib.state = state;
    for (const handler of [...lib.stateHandlers]) handler(state);
};
/** Every open watch of the plugin's live query is answered with the plugin's own bytes. */
const answer = async (name = "shared.answer") => {
    for (const one of lib.opened.filter((open) => !open.stopped)) one.onItem({ block: 43, pending: false, followed: true, answer: fixture(name) });
    await settle();
};
/** `markup` as the page holds it once it is drawn. */
const drawnAs = (markup: string) => {
    const place = document.createElement("span");
    place.innerHTML = markup;
    return place.innerHTML;
};

let up: { stop(): void }[] = [];
/** The real page, opened at `hash`, with whoever the plugin says is there. */
const open = async (hash = "", state: State = { status: "live", user: "alice", reason: "" }) => {
    await go(hash);
    lib.state = state;
    const page = document.createElement("main");
    document.body.replaceChildren(page);
    up.push(mountLive(page, hooks));
    await settle();
    const q = <T extends HTMLElement = HTMLElement>(selector: string) => page.querySelector<T>(selector);
    const type = async (typed: string) => {
        const input = q<HTMLInputElement>(`#${CALLED.id}`)!;
        input.value = typed;
        input.dispatchEvent(new Event("input", { bubbles: true }));
        await settle();
    };
    const asked = (method: string) => lib.calls.filter(([, called]) => called === method).map(([as, , args]) => [as, args]);
    return { page, q, type, asked };
};

beforeEach(async () => {
    lib.opened.length = 0;
    lib.calls.length = 0;
    lib.rounds.length = 0;
    lib.refusals = {};
    lib.partsAsked = 0;
    lib.parts = () => new Promise(() => {});
    lib.stateHandlers.clear();
    lib.sessionHandlers.clear();
    lib.state = { status: "live", user: "alice", reason: "" };
    document.body.replaceChildren();
    await go("");
});
afterEach(() => {
    for (const app of up) app.stop();
    up = [];
    vi.useRealTimers();
});

describe("the real page, for a visitor who is not signed in", () => {
    it("draws nothing and starts the library's sign-in round, once, naming no address: the round brings them back to where they are, the fragment kept", async () => {
        const { page } = await open("#new", { status: "live", user: "", reason: "" });
        expect.soft([page.childNodes.length, page.textContent]).toEqual([0, ""]);
        expect.soft(lib.rounds).toEqual([undefined]);
        // (Told again that nobody is there, as at each change of the plugin's state: no second round.)
        setState({ status: "stale", user: "", reason: "" });
        setState({ status: "live", user: "", reason: "" });
        await settle();
        expect.soft([page.childNodes.length, lib.rounds, window.location.hash]).toEqual([0, [undefined], "#new"]);
        // (Nothing was asked of the plugin for nobody, and no robots' parts were fetched for a page that draws nothing.)
        expect.soft([lib.calls, lib.opened.length, lib.partsAsked]).toEqual([[], 0, 0]);
    });

    it("draws nothing and starts no round while the plugin has not said who is there; then the page, for whoever is", async () => {
        const { page, q } = await open("#new", { status: "starting", user: "", reason: "" });
        expect.soft([page.childNodes.length, lib.rounds]).toEqual([0, []]);
        setState({ status: "live", user: "alice", reason: "" });
        await settle();
        expect.soft([!!q("#new-account"), [...page.querySelectorAll<HTMLElement>("#owners [data-owner]")].map((row) => row.dataset.owner), lib.rounds]).toEqual([true, ["alice"], []]);
    });
});

describe("the real page, for whoever is signed in", () => {
    it("lists the person's accounts as the plugin answers them, each row a link to the account's own page: the site's first page, at what waits where something does", async () => {
        const { page } = await open("");
        await answer();
        expect([...page.querySelectorAll<HTMLElement>("#accounts [data-account]")].map((row) => [row.dataset.account, row.getAttribute("href")])).toEqual([
            ["famtrust", "/#/famtrust/people"],
            ["larimerllc", "/#/larimerllc/waiting"],
        ]);
    });

    it("asks the plugin of each name that keeps to the rule whether it would be refused, and has Create account off with the plugin's own sentence", async () => {
        const said = "An account cannot be named weekend-trip-of-2027 yet. Try a shorter or simpler name.";
        lib.refusals = { "weekend-trip-of-2027": said };
        const { q, type, asked } = await open("#new");
        // (The rule is asked for once, as whoever is there: a constant of the plugin's program.)
        expect.soft(asked("name_rule")).toEqual([["", {}]]);
        await type("weekend-trip");
        expect.soft(asked("name_refusal")).toEqual([["", { name: "weekend-trip" }]]);
        expect.soft([q<HTMLButtonElement>("#create")!.disabled, q("#why-off")]).toEqual([false, null]);
        await type("weekend-trip-of-2027");
        expect.soft(asked("name_refusal").at(-1)).toEqual(["", { name: "weekend-trip-of-2027" }]);
        expect.soft([q<HTMLButtonElement>("#create")!.disabled, q("#why-off")?.textContent]).toEqual([true, said]);
    });

    it("draws no price and nothing of what the person has: no network says either, and the price's place stays", async () => {
        const { page, q, type } = await open("#new");
        await type("weekend-trip");
        expect.soft([q("#price"), q("#price-help"), page.querySelectorAll(".name-facts").length, q(".name-facts")?.textContent]).toEqual([null, null, 1, ""]);
    });

    it("makes the account by one call of the plugin as the person, and is then on the list", async () => {
        const { type, q, asked } = await open("#new");
        await type("weekend-trip");
        q<HTMLFormElement>("#new-account")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
        await settle();
        expect.soft(asked("create")).toEqual([["alice", { name: "weekend-trip", needed: 1, control: 1, invited: [] }]]);
        expect.soft([window.location.hash, !!q("#list, #welcome")]).toEqual(["", true]);
    });

    it("leads from “A separate account” to the first page of the app that makes invitations, and says no fee", async () => {
        const { q } = await open("#new");
        expect.soft(q("#separate-link")?.getAttribute("href")).toBe("#separate");
        await go("#separate");
        expect.soft([q("#continue")?.getAttribute("href"), q("#separate-cost"), q("#separate-fee")]).toEqual(["https://invite.example/", null, null]);
    });

    it("says of an account's image only what is so on a network today: the guide has exactly the examples that need nothing, in the long text and at the form", async () => {
        const free = imageGuide({ paid: false }).examples.map((one) => one.id);
        expect.soft(imageGuide({ paid: true }).examples.length).toBeGreaterThan(free.length);
        const shows = (root: ParentNode) => [...root.querySelectorAll<HTMLElement>(".image-guide li[data-shows]")].map((one) => one.dataset.shows);
        const { page, q } = await open("#details");
        expect.soft(shows(page)).toEqual(free);
        await go("#new");
        q<HTMLButtonElement>(`#${NAME_IMAGE.id}`)!.click();
        expect.soft(shows(document)).toEqual(free);
    });
});

describe("the robots of the real page", () => {
    /** An owner's face on the form: the place it is drawn in, and what is drawn there. */
    const face = (page: HTMLElement) => page.querySelector<HTMLElement>('#owners [data-image-of="alice"]')!;
    const RIM = () => drawnAs(personCoin("alice", { size: 44 }).svg);
    const ROBOT = () => drawnAs(personCoin("alice", { size: 44, robots: ROBOT_PARTS }).svg);
    const size = (place: HTMLElement) => [place.dataset.imageSize, place.querySelector("svg")?.getAttribute("width"), place.querySelector("svg")?.getAttribute("height"), place.className];

    it("are asked of the library when a view that draws an image is drawn: the ring is there at once, the robot when the parts are in, in the same place", async () => {
        let arrive = (_parts: RobotParts) => {};
        lib.parts = () => new Promise<RobotParts>((done) => void (arrive = done));
        const { page } = await open("#new");
        const place = face(page);
        const before = size(place);
        expect.soft([lib.partsAsked, place.innerHTML === RIM(), RIM() === ROBOT()]).toEqual([1, true, false]);
        arrive(ROBOT_PARTS);
        await settle();
        // (The same place, of the same size: only what is inside it was drawn anew.)
        expect.soft([face(page) === place, place.innerHTML === ROBOT(), size(place)]).toEqual([true, true, before]);
    });

    it("leave the ring when the parts could not be fetched: nothing is said, nothing is asked again on a clock, and the next view asks anew", async () => {
        await go("#new");
        // (The clock is the test's from here: whatever the page would do later, it does when the test says so.)
        vi.useFakeTimers();
        lib.parts = () => Promise.reject(new Error("the file is not there"));
        const page = document.createElement("main");
        document.body.replaceChildren(page);
        up.push(mountLive(page, hooks));
        await vi.advanceTimersByTimeAsync(5);
        const said = wordsDrawn(page);
        expect.soft([lib.partsAsked, face(page).innerHTML === RIM(), said.includes("New account")]).toEqual([1, true, true]);
        // (A day later: the same, and nothing asked for them meanwhile.)
        await vi.advanceTimersByTimeAsync(24 * 60 * 60 * 1000);
        expect.soft([lib.partsAsked, face(page).innerHTML === RIM(), wordsDrawn(page) === said]).toEqual([1, true, true]);
        vi.useRealTimers();
        // (Another view is drawn: asked for again, there; and once they can be had the robot is drawn.)
        lib.parts = () => Promise.resolve(ROBOT_PARTS);
        await go("#how");
        await go("#new");
        expect.soft([lib.partsAsked, face(page).innerHTML === ROBOT()]).toEqual([3, true]);
    });
});
