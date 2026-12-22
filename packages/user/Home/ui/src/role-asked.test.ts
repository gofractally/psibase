import { describe, expect, it } from "vitest";

// (THE OTHER SIDE, as it is in the tree: the legacy frame's own asker, and its own reading of the answer for a page's
// call. What Home answers is fed to them, so that what an answer leads to is run and not read.)
import { ROLE_ASK_MS, type RoleDoors, type RoleOfPage, roleForCall } from "../../../Supervisor/ui/src/host/roles-submit";
import { type AskAt, ROLES_ASK, ROLES_ASK_REPLY, roleAsked } from "./role-asked";

const SUPERVISOR = "https://supervisor.example.test";
const SHOWN = "chat";
const OTHER = "tokens";
/** An app that has no frame under the dock, and whose page the dock has put up in its own window (the page of a layer of the stack, or of an approval). */
const PUT_UP = "auth-multi";

/** A window that can be answered: what was posted to it, and at which origin. */
const windowOf = (parent: unknown) => {
    const posted: { message: unknown; origin: string }[] = [];
    return { parent, posted, postMessage: (message: unknown, origin: string) => void posted.push({ message, origin }) };
};

/** The dock: one app that has a frame under it (`SHOWN`), one whose page it has put up in its own window (`PUT_UP`), what the stack says of an app, and who asks. */
const dock = (word: ReturnType<AskAt["word"]> = { role: "none" }) => {
    const slot = { name: "the slot of the app that is shown" };
    const page = { name: "the page the dock put up in its own window" };
    const asked: string[] = [];
    const at: AskAt = {
        supervisor: () => SUPERVISOR,
        isApp: (name): name is string => typeof name === "string" && /^[a-z][a-z0-9-]*$/.test(name),
        slotOf: (app) => (app === SHOWN ? slot : undefined),
        putUp: (app) => (app === PUT_UP ? [page] : []),
        word: (app) => (asked.push(app), word),
    };
    return {
        at,
        /** The apps the stack was read for. */
        asked,
        /** The legacy frame of the page of the app that is shown: a frame of that app's slot. */
        ofShown: windowOf(slot),
        /** The legacy frame of the page the dock put up in its own window: a frame of that page. */
        ofPutUp: windowOf(page),
        /** A frame of the supervisor's under a page the dock did not put there for the app it names. */
        stray: windowOf({ name: "another window" }),
    };
};
const asks = (app: unknown, more: object = {}) => ({ type: ROLES_ASK, id: "q1", app, ...more });
const REFUSED = { message: { type: ROLES_ASK_REPLY, id: "q1", role: "refused", words: "Nothing was done: this page was not opened by Home" }, origin: SUPERVISOR };

/**
 * A LEGACY PAGE'S CALL, AS ITS FRAME READS THE DOCK'S ANSWER (the supervisor's own `roleForCall`), with the dock played
 * by Home's listener: what it posts is heard by `roleAsked` as from `from`, and what Home posts back is heard by it.
 * `role`: what the call runs in (undefined: it does not run); `refused`: what the page's call was refused with;
 * `waited`: the waits that were still running when the dock had heard, each then let run out.
 */
const supervisorCalls = async (d: ReturnType<typeof dock>, from: ReturnType<typeof windowOf>, app: string) => {
    const timers: { then(): void; ms: number; stopped: boolean }[] = [];
    let hears: ((data: unknown) => void) | undefined;
    let passed = 0;
    const doors: RoleDoors = {
        post: (message) => {
            roleAsked({ data: message, origin: SUPERVISOR, source: from }, d.at);
            // (Whatever Home posted while it heard the question is in the frame's hands before `post` returns.)
            for (const one of from.posted.slice(passed)) hears?.(one.message);
            passed = from.posted.length;
        },
        hear: (heard) => {
            hears = heard;
            return () => void (hears = undefined);
        },
        timer: (then, ms) => {
            const timer = { then, ms, stopped: false };
            timers.push(timer);
            return () => void (timer.stopped = true);
        },
    };
    const call: { runs: boolean; role?: RoleOfPage; refused: string[] } = { runs: false, refused: [] };
    void roleForCall(app, (words) => void call.refused.push(words), doors).then((role) => {
        call.role = role;
        call.runs = role !== undefined;
    });
    await new Promise<void>((go) => setTimeout(go, 0));
    const waited = timers.filter((timer) => !timer.stopped).map((timer) => timer.ms);
    for (const timer of timers) if (!timer.stopped) timer.then();
    await new Promise<void>((go) => setTimeout(go, 0));
    return { ...call, waited };
};

describe("a legacy page's frame asks whether its app is used in a role: the frame of the page of an app the dock shows", () => {
    it("is answered what the stack says of its app, at once: no role, not known yet, or the role and the account told", () => {
        for (const [word, said] of [
            [{ role: "none" }, { role: "none" }],
            [{ role: "unknown" }, { role: "unknown" }],
            [{ role: "role", as: "team" }, { role: "role", as: "team" }],
        ] as const) {
            const d = dock(word);
            roleAsked({ data: asks(SHOWN), origin: SUPERVISOR, source: d.ofShown }, d.at);
            // (Answered inside the call that heard it, to the window that asked, at the supervisor's origin.)
            expect(d.ofShown.posted).toEqual([{ message: { type: ROLES_ASK_REPLY, id: "q1", ...said }, origin: SUPERVISOR }]);
            expect(d.asked).toEqual([SHOWN]);
        }
    });
    it("the supervisor's own asker hears it before its wait is over, and the page's call runs in what the dock said", async () => {
        for (const word of [{ role: "none" }, { role: "role", as: "team" }] as const) {
            const d = dock(word);
            expect(await supervisorCalls(d, d.ofShown, SHOWN)).toEqual({ runs: true, role: word, refused: [], waited: [] });
        }
    });
});

describe("a legacy page's frame asks whether its app is used in a role: the frame of a page the dock put up in its own window (a layer's page, an approval's)", () => {
    it("IS ANSWERED WHAT THE STACK SAYS OF ITS APP, as the frame of a slot's page is: it is the dock that opened it (an app with no frame under the dock too)", () => {
        for (const [word, said] of [
            [{ role: "none" }, { role: "none" }],
            [{ role: "unknown" }, { role: "unknown" }],
            [{ role: "role", as: "team" }, { role: "role", as: "team" }],
        ] as const) {
            const d = dock(word);
            roleAsked({ data: asks(PUT_UP), origin: SUPERVISOR, source: d.ofPutUp }, d.at);
            expect(d.ofPutUp.posted).toEqual([{ message: { type: ROLES_ASK_REPLY, id: "q1", ...said }, origin: SUPERVISOR }]);
            expect(d.asked).toEqual([PUT_UP]);
        }
    });
    it("the supervisor's own asker hears it before its wait is over, and the page's call runs: the page of an account's own sign-in service acts for the person", async () => {
        const d = dock({ role: "none" });
        expect(await supervisorCalls(d, d.ofPutUp, PUT_UP)).toEqual({ runs: true, role: { role: "none" }, refused: [], waited: [] });
    });
    it("FOR ITS OWN APP ONLY: asking for another app it is refused, and so is any other window that names the app whose page is up", () => {
        const d = dock({ role: "role", as: "team" });
        for (const [from, app] of [
            [d.ofPutUp, SHOWN],
            [d.ofPutUp, OTHER],
            [d.stray, PUT_UP],
            [d.ofShown, PUT_UP],
        ] as const) {
            from.posted.length = 0;
            roleAsked({ data: asks(app), origin: SUPERVISOR, source: from }, d.at);
            expect(from.posted).toEqual([REFUSED]);
        }
        expect(d.asked).toEqual([]);
    });
});

describe("a legacy page's frame asks whether its app is used in a role: a window that may not ask", () => {
    it("A FRAME THAT IS NOT UNDER THE NAMED APP'S SLOT IS REFUSED IN WORDS, at once: it is not left without an answer, and the stack is not read for it", () => {
        const d = dock({ role: "role", as: "team" });
        // (An app that has no frame under the dock; and the frame of one app's page asking for another.)
        for (const [from, app] of [
            [d.stray, OTHER],
            [d.stray, SHOWN],
            [d.ofShown, OTHER],
        ] as const) {
            from.posted.length = 0;
            roleAsked({ data: asks(app), origin: SUPERVISOR, source: from }, d.at);
            expect(from.posted).toEqual([REFUSED]);
        }
        expect(d.asked).toEqual([]);
    });
    it("such a frame's page: the supervisor's own reader runs NOTHING, a read included, waits for nothing, and refuses the call in the dock's words", async () => {
        for (const word of [{ role: "none" }, { role: "role", as: "team" }] as const) {
            const d = dock(word);
            expect(await supervisorCalls(d, d.stray, OTHER)).toEqual({ runs: false, role: undefined, refused: ["Nothing was done: this page was not opened by Home"], waited: [] });
        }
    });
});

describe("a legacy page's frame asks whether its app is used in a role: who is heard", () => {
    it("a message that is not from the supervisor's own origin gets nothing, whoever's frame its window is", () => {
        const d = dock();
        for (const origin of ["https://chat.example.test", "https://supervisor.example.test.evil.test", "http://supervisor.example.test", "null", ""]) {
            for (const from of [d.ofShown, d.stray]) {
                roleAsked({ data: asks(SHOWN), origin, source: from }, d.at);
                expect(from.posted).toEqual([]);
            }
        }
    });
    it("a message with no window to answer, another message, a question without its number, or one that names no app gets nothing: there is nothing to answer to", () => {
        const d = dock();
        expect(() => roleAsked({ data: asks(SHOWN), origin: SUPERVISOR, source: null }, d.at)).not.toThrow();
        for (const data of [null, undefined, "ROLES_ASK", { type: "ROLES_SUBMIT", id: "q1", app: SHOWN }, { type: ROLES_ASK_REPLY, id: "q1", app: SHOWN }, asks(SHOWN, { id: 1 }), asks(SHOWN, { id: undefined }), asks(undefined), asks(7), asks(""), asks("Not An App")]) {
            for (const from of [d.ofShown, d.stray]) roleAsked({ data, origin: SUPERVISOR, source: from }, d.at);
        }
        expect([d.ofShown.posted, d.stray.posted, d.asked]).toEqual([[], [], []]);
    });
    it("NO ANSWER NEVER MEANS \"NO ROLE\": where the dock answers nothing, the supervisor's frame waits its one wait, runs NOTHING, and refuses the page's call with its one sentence", async () => {
        const d = dock();
        expect(await supervisorCalls(d, d.ofShown, "Not An App")).toEqual({ runs: false, role: undefined, refused: ["no-answer: Home did not say who you are acting as: nothing was sent"], waited: [ROLE_ASK_MS] });
    });
});
