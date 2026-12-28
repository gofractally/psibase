import { afterEach, describe, expect, it, vi } from "vitest";

import { QUIET_ATTRIBUTES, WORDS_A_MANAGER_READS } from "../../../CommonApi/common/packages/common-lib/src/quiet-field";
import { type AddDoings, type AddParts, type May, addLands, addRowShown, addText, cantAdd, mayAdd, mountAddField, whyNot } from "./add-field";
import { nextAsked, parse, welcomeAsked } from "./desk";
import { type ListState, mayChange } from "./grid";
import { settingsAt } from "./settings-core";

/** A part of the page, stood in for: what was set on it, and what listens to it. */
const part = (attributes: Record<string, string> = {}) => {
    const has = new Map(Object.entries(attributes));
    const heard = new Map<string, ((event: { preventDefault(): void }) => void)[]>();
    return {
        has,
        value: "",
        disabled: false,
        hidden: false,
        textContent: "",
        setAttribute: (name: string, value: string) => void has.set(name, String(value)),
        removeAttribute: (name: string) => void has.delete(name),
        addEventListener: (kind: string, hears: (event: { preventDefault(): void }) => void) => void heard.set(kind, [...(heard.get(kind) ?? []), hears]),
        /** The browser says it: whoever listens for that kind hears it. Handed back, for each who heard it: whether it kept the browser from doing what it does by itself. */
        fire: (kind: string) => {
            return (heard.get(kind) ?? []).map((hears) => { let kept = false; hears({ preventDefault: () => void (kept = true) }); return kept; });
        },
        /** The kinds of event something listens for on this part. */
        kinds: () => [...heard.keys()],
    };
};
/** Everything that follows an answer has run. */
const settled = async () => {
    for (let turn = 0; turn < 8; turn++) await Promise.resolve();
};

/**
 * THE ROW MOUNTED over stand-ins. `now`: what this device knows (the test changes it). `did`: what was DONE, in order
 * (the chain asked, an add, her apps asked for again). `touched`: EVERY doing the row reached for, by name, whether it
 * is one of its own or not. `asked`: the askings of the chain that wait for the test's answer.
 */
const row = (knows: Partial<{ may: May; has: string[]; full: boolean }> = {}) => {
    const now = { may: "yes" as May, has: [] as string[], full: false, ...knows };
    const did: string[] = [];
    const touched = new Set<string>();
    const asked: { say(said: "exists" | "none" | undefined): Promise<void>; fail(): Promise<void> }[] = [];
    const real: AddDoings = {
        isAccount: (text) => /^[a-z][a-z0-9]*$/.test(text),
        standing: (account) => {
            did.push(`standing ${account}`);
            return new Promise((answer, refuse) =>
                asked.push({
                    say: async (said) => {
                        answer(said);
                        await settled();
                    },
                    fail: async () => {
                        refuse(new Error("no answer"));
                        await settled();
                    },
                }),
            );
        },
        has: (account) => now.has.includes(account),
        full: () => now.full,
        may: () => now.may,
        add: (account) => {
            did.push(`add ${account}`);
            now.has.push(account);
        },
        again: () => void did.push("again"),
    };
    const doings = new Proxy(real, { get: (of, name, to) => (touched.add(String(name)), Reflect.get(of, name, to) as unknown) });
    const parts = { form: part(), field: part({ name: "username", autocomplete: "username" }), go: part(), said: part(), again: part() };
    const handed = mountAddField(parts as unknown as AddParts, doings);
    return {
        now,
        did,
        touched,
        asked,
        parts,
        handed,
        /** She types: the field's text as the browser then has it, and the field's own event. */
        type: (text: string) => {
            parts.field.value = text;
            parts.field.fire("input");
        },
        /** "Add" is pressed, or Enter in the field: the form's own event, sent whatever the button says. */
        press: () => parts.form.fire("submit"),
        /** What the row shows now. */
        shows: () => ({ text: parts.field.value, line: parts.said.textContent, add: !parts.go.disabled, again: !parts.again.hidden }),
    };
};

describe('"Add an app", the field\'s text (addText): the account\'s name exactly as it would be added', () => {
    it.each([
        ["Shop", "shop"],
        ["@shop", "shop"],
        [" sh op ", "shop"],
        ["x".repeat(40), "x".repeat(32)],
        ["sh@p", "sh@p"],
        ["@@shop", "@shop"],
    ])("typed %j, it reads %j: lower case, no space, no @ at its start, 32 at the most", (typed, text) => {
        expect(addText(typed)).toBe(text);
    });
});

describe('"Add an app": NOTHING BUT HER TYPING FILLS THE FIELD, and nothing else presses its button', () => {
    afterEach(() => vi.useRealTimers());
    it("what the mounted row hands the dock is `draw` and `clear` and nothing else: no way to hand it a name or a press", () => {
        expect(Object.keys(row().handed).sort()).toEqual(["clear", "draw"]);
    });
    it("mounted, with nothing typed, it reaches for none of its doings (the dock mounts it before everything they need is there)", () => {
        expect([...row().touched]).toEqual([]);
    });
    it("it listens for her typing in the field, for the form's one press, and for the press on \"Try again\"; for nothing else (not for the field being left or resting)", () => {
        const { parts } = row();
        expect([parts.form.kinds(), parts.field.kinds(), parts.go.kinds(), parts.said.kinds(), parts.again.kinds()]).toEqual([["submit"], ["input"], [], [], ["click"]]);
    });
    it("no clock is set by typing or by the press: nothing is asked later by itself, and no press is held back for a time", async () => {
        vi.useFakeTimers();
        const p = row();
        p.type("shop");
        p.press();
        await p.asked[0].say("exists");
        expect(vi.getTimerCount()).toBe(0);
    });
    it("`parse` hands the dock an app and its place and nothing else, whatever the address says of adding", () => {
        expect(Object.keys(parse("/@shop/add=shop", "?add=shop", "#add=shop") ?? {}).sort()).toEqual(["app", "path"]);
    });
    it("and nothing at all at the landing page's own address", () => {
        expect(parse("/", "?add=shop", "#add=shop")).toBeUndefined();
    });
    it("`nextAsked` hands an app and its place (and, for a place of the dock's own, the place a kept part is under) and nothing else", () => {
        expect([nextAsked("?next=shop/x&add=shop"), nextAsked("?next=home/@shop/x%3Fadd%3Dshop&add=shop")].map((place) => Object.keys(place ?? {}).sort())).toEqual([["app", "path"], ["app", "key", "path"]]);
    });
    it("`welcomeAsked` hands the step a welcome is at and nothing else", () => {
        expect(Object.keys(welcomeAsked("/", "?welcome&add=shop") ?? {})).toEqual(["at"]);
    });
    it("`settingsAt` hands the one word after `#settings` and nothing else", () => {
        expect(Object.keys(settingsAt("/", "#settings/add=shop") ?? {})).toEqual(["word"]);
    });
});

describe('"Add an app": ONLY AN ACCOUNT THAT EXISTS IS ADDED, by the chain\'s own answer to her press', () => {
    it("NOTHING TYPED: no line, \"Add\" is not offered, and a press does nothing", () => {
        const p = row();
        p.press();
        expect([p.shows(), p.did]).toEqual([{ text: "", line: "", add: false, again: false }, []]);
    });
    it("THE CHAIN SAYS THERE IS NO SUCH ACCOUNT: the line says so, nothing is added, and \"Add\" is not offered for that very text", async () => {
        const p = row();
        p.type("shop");
        p.press();
        await p.asked[0].say("none");
        expect([p.shows(), p.did]).toEqual([{ text: "shop", line: '"shop" is not an account on this network.', add: false, again: false }, ["standing shop"]]);
    });
    it("until the text changes: the same name typed again is asked about again by her press (an account may have been made since)", async () => {
        const p = row();
        p.type("shop");
        p.press();
        await p.asked[0].say("none");
        p.type("shopx");
        p.type("shop");
        const again = p.shows();
        p.press();
        expect([again, p.did]).toEqual([{ text: "shop", line: "", add: true, again: false }, ["standing shop", "standing shop"]]);
    });
    it("THE CHAIN COULD NOT BE ASKED: the line says so, nothing is added, and the same press asks once more", async () => {
        const p = row();
        p.type("shop");
        p.press();
        await p.asked[0].say(undefined);
        const said = p.shows();
        p.press();
        expect([said, p.did]).toEqual([{ text: "shop", line: 'The network could not be asked about "shop" just now.', add: true, again: false }, ["standing shop", "standing shop"]]);
    });
    it("an asking that fails is \"could not be asked\" too: nothing is concluded from it", async () => {
        const p = row();
        p.type("shop");
        p.press();
        await p.asked[0].fail();
        expect([p.shows(), p.did]).toEqual([{ text: "shop", line: 'The network could not be asked about "shop" just now.', add: true, again: false }, ["standing shop"]]);
    });
    it("\"could not be asked\" goes when the text changes: typed on and typed back to the same text, the line is empty and \"Add\" is offered", async () => {
        const p = row();
        p.type("shop");
        p.press();
        await p.asked[0].say(undefined);
        p.type("shopx");
        p.type("shop");
        expect(p.shows()).toEqual({ text: "shop", line: "", add: true, again: false });
    });
    it("A NAME NO ACCOUNT CAN HAVE: the line says so, \"Add\" is not offered, and the chain is NOT asked", () => {
        const p = row();
        p.type("9shop");
        p.press();
        expect([p.shows(), p.did]).toEqual([{ text: "9shop", line: '"9shop" is not an account on this network.', add: false, again: false }, []]);
    });
});

describe('"Add an app": WHAT IS ADDED IS THE VERY TEXT THE FIELD SHOWS at her press', () => {
    it("typed with a capital, an @ and spaces, the field reads the name as an account has it; the press asks about that name and adds that name", async () => {
        const p = row();
        p.type(" @Shop ");
        const read = p.parts.field.value;
        p.press();
        await p.asked[0].say("exists");
        expect([read, p.did]).toEqual(["shop", ["standing shop", "add shop"]]);
    });
    it("WHILE THE CHAIN IS ASKED the line says that it is looking, and \"Add\" is not offered", () => {
        const p = row();
        p.type("shop");
        p.press();
        expect(p.shows()).toEqual({ text: "shop", line: 'Looking for "shop"…', add: false, again: false });
    });
    it("and a second press meanwhile asks nothing more", () => {
        const p = row();
        p.type("shop");
        p.press();
        p.press();
        expect(p.did).toEqual(["standing shop"]);
    });
    it("TYPING WHILE THE CHAIN IS ASKED DROPS THE ANSWER: nothing is added for a name that is no longer in the field", async () => {
        const p = row();
        p.type("shop");
        p.press();
        p.type("shopx");
        await p.asked[0].say("exists");
        expect([p.shows(), p.did]).toEqual([{ text: "shopx", line: "", add: true, again: false }, ["standing shop"]]);
    });
    it("nor where she typed on and came back to the same text: the press was for the text as it stood", async () => {
        const p = row();
        p.type("shop");
        p.press();
        p.type("shopx");
        p.type("shop");
        await p.asked[0].say("exists");
        expect([p.shows(), p.did]).toEqual([{ text: "shop", line: "", add: true, again: false }, ["standing shop"]]);
    });
});

describe('"Add an app": NOTHING IS FETCHED OR FRAMED BY IT, and what it writes is her own list', () => {
    it("FROM HER TYPING TO THE ADD the chain is asked once about the name and the name is added once; the row reaches for nothing that opens or frames anything", async () => {
        const p = row();
        p.type("shop");
        p.press();
        await p.asked[0].say("exists");
        expect([p.did, [...p.touched].sort()]).toEqual([["standing shop", "add shop"], ["add", "full", "has", "isAccount", "may", "standing"]]);
    });
    it("ONE PRESS, ONE ADD: then the field is empty, the line says that it is on her Home, \"Add\" is not offered and a second press adds nothing", async () => {
        const p = row();
        p.type("shop");
        p.press();
        await p.asked[0].say("exists");
        p.press();
        expect([p.shows(), p.did]).toEqual([{ text: "", line: "@shop is on your Home now.", add: false, again: false }, ["standing shop", "add shop"]]);
    });
    it("that line stands until she types again, and does not come back", async () => {
        const p = row();
        p.type("shop");
        p.press();
        await p.asked[0].say("exists");
        p.type("c");
        p.type("");
        expect(p.shows()).toEqual({ text: "", line: "", add: false, again: false });
    });
});

describe('"Add an app": WHERE THE PRESS WOULD FAIL BY WHAT THIS DEVICE KNOWS it is not offered, the line says why, and the chain is not asked', () => {
    it.each([
        ["the account is on her Home already", { has: ["shop"] }, "@shop is already on your Home.", false],
        ["her home screen is full", { full: true }, "Your home screen is full.", false],
        ["the page's own host is not connected", { may: "no-network" as May }, "No network", false],
        ["her apps could not be loaded (with the press that asks for them again)", { may: "cant" as May }, "Can't load your apps", true],
        ["her apps are being read for the first time", { may: "loading" as May }, "Loading your apps…", false],
    ])("%s", (_, knows, line, again) => {
        const p = row(knows);
        p.type("shop");
        p.press();
        expect([p.shows(), p.did]).toEqual([{ text: "shop", line, add: false, again }, []]);
    });
    it("WHERE SEVERAL HOLD, ONE LINE: no network; then her apps being read; then not loaded; then a name no account can have; then already on her Home; then full", () => {
        const lines = (["no-network", "loading", "cant", "yes"] as May[]).map((may) => {
            const p = row({ may, has: ["9shop"], full: true });
            p.type("9shop");
            return p.shows().line;
        });
        const p = row({ has: ["shop"], full: true });
        p.type("shop");
        expect([...lines, p.shows().line]).toEqual(["No network", "Loading your apps…", "Can't load your apps", '"9shop" is not an account on this network.', "@shop is already on your Home."]);
    });
    it('"Try again", where her apps could not be loaded, asks for them again and adds nothing', () => {
        const p = row({ may: "cant" });
        p.type("shop");
        p.parts.again.fire("click");
        expect(p.did).toEqual(["again"]);
    });
    it.each([
        ["the network is lost", { may: "no-network" as May }, "No network"],
        ["her home screen filled up", { full: true }, "Your home screen is full."],
    ])("WHAT THIS DEVICE KNOWS IS LOOKED AT ONCE MORE WHEN THE CHAIN ANSWERS: %s meanwhile, and nothing is added", async (_, meanwhile, line) => {
        const p = row();
        p.type("shop");
        p.press();
        Object.assign(p.now, meanwhile);
        await p.asked[0].say("exists");
        expect([p.shows(), p.did]).toEqual([{ text: "shop", line, add: false, again: false }, ["standing shop"]]);
    });
    it("what this device knows changed with no typing of hers: the row says so when the dock draws it (`draw`)", () => {
        const p = row({ may: "no-network" });
        p.type("shop");
        p.now.may = "yes";
        const before = p.shows();
        p.handed.draw();
        expect([before, p.shows()]).toEqual([{ text: "shop", line: "No network", add: false, again: false }, { text: "shop", line: "", add: true, again: false }]);
    });
});

describe('"Add an app": ANOTHER ACCOUNT IN USE (a sign-out, a role entered or left) empties it (`clear`)', () => {
    it("the field is emptied, and an answer on its way adds nothing to the other account's list", async () => {
        const p = row();
        p.type("shop");
        p.press();
        p.handed.clear();
        await p.asked[0].say("exists");
        expect([p.shows(), p.did]).toEqual([{ text: "", line: "", add: false, again: false }, ["standing shop"]]);
    });
    it("and nothing is said of what the account before added", async () => {
        const p = row();
        p.type("shop");
        p.press();
        await p.asked[0].say("exists");
        p.handed.clear();
        expect(p.shows()).toEqual({ text: "", line: "", add: false, again: false });
    });
});

describe('"Add an app": the field is nobody\'s sign-in (common-lib quiet-field)', () => {
    it("every attribute the library gives such a field, no `name`, an example for a placeholder, and no word a password manager reads in its id, placeholder or label", () => {
        const { has } = row().parts.field;
        const words = [has.get("id"), has.get("placeholder"), has.get("aria-label")];
        expect({ name: has.has("name"), quiet: Object.entries(QUIET_ATTRIBUTES).filter(([name, value]) => has.get(name) !== value), words, read: words.filter((word) => word === undefined || WORDS_A_MANAGER_READS.test(word)) }).toEqual({
            name: false,
            quiet: [],
            words: ["add-app-field", "chat", "Add an app"],
            read: [],
        });
    });
});

describe('"Add an app": whether an add can be made now, by what this device knows (mayAdd)', () => {
    const all = [true, false].flatMap((down) =>
        (["copy", "known", "unasked"] as ListState[]).flatMap((state) => [true, false].flatMap((own) => [true, false].flatMap((remote) => [true, false].map((fileRead) => ({ down, state, own, remote, fileRead }))))),
    );
    it('"yes" exactly where "Add" and "Remove" are offered (grid.ts `mayChange`), whatever else holds', () => {
        expect(all.filter((of) => (mayAdd(of) === "yes") !== mayChange(of))).toEqual([]);
    });
    it("else why not: no network first; then her list still being read; then not loaded (the starting grid could not be asked; or it would be her first list and this device has not seen what her file holds)", () => {
        const seen = { own: true, remote: true, fileRead: true };
        expect([
            mayAdd({ down: true, state: "copy", ...seen }),
            mayAdd({ down: true, state: "unasked", ...seen }),
            mayAdd({ down: false, state: "copy", ...seen }),
            mayAdd({ down: false, state: "unasked", ...seen }),
            mayAdd({ down: false, state: "known", own: false, remote: true, fileRead: false }),
        ]).toEqual(["no-network", "no-network", "loading", "cant", "cant"]);
    });
});

describe('"Add an app": where the row is shown on the landing page (addRowShown)', () => {
    it.each([
        ["signed in, the home screen up", { signedIn: true, store: false, cantInPlace: false }, true],
        ["nobody signed in", { signedIn: false, store: false, cantInPlace: false }, false],
        ["the store's list is up", { signedIn: true, store: true, cantInPlace: false }, false],
        ["the home screen's own place says that her apps could not be loaded", { signedIn: true, store: false, cantInPlace: true }, false],
    ])("%s", (_, of, shown) => {
        expect(addRowShown(of)).toBe(shown);
    });
});

describe('"Add an app": the tab\'s address after an add (addLands)', () => {
    it.each([
        ["the address names the very account added: it is left for the landing page's", parse("/@shop/x"), true],
        ["it names another account: it stays", parse("/@notes/x"), false],
        ["it is the landing page's own: it stays", parse("/"), false],
    ])("%s", (_, named, lands) => {
        expect(addLands(named, "shop")).toBe(lands);
    });
});

describe('"Add an app": the press stays on the page', () => {
    it("the form's press is taken by the row and the form is sent nowhere: the browser does not load the page anew", () => {
        const p = row();
        p.type("shop");
        expect(p.press()).toEqual([true]);
    });
});

describe("why an app cannot be added or removed now, by what this device knows, as a line says it (whyNot)", () => {
    it.each([
        ["it can: nothing is said", "yes" as May, undefined],
        ["the page's own host is not connected", "no-network" as May, { line: "No network" }],
        ["her apps are being read for the first time", "loading" as May, { line: "Loading your apps…" }],
        ["her apps could not be loaded: the press that asks for them again goes with the line", "cant" as May, { line: "Can't load your apps", again: true }],
    ])("%s", (_, may, said) => {
        expect(whyNot(may)).toEqual(said);
    });
});

describe("why an app that is not on the home screen cannot be put there now, as the one line beside a press that is not offered (cantAdd)", () => {
    it.each([
        ["it can, and there is room: nothing is said", "yes" as May, false, undefined],
        ["the page's own host is not connected", "no-network" as May, false, "No network"],
        ["her apps are being read for the first time", "loading" as May, false, "Loading your apps…"],
        ["her apps could not be loaded", "cant" as May, false, "Can't load your apps"],
        ["it could be written, and her home screen holds as many apps as it can", "yes" as May, true, "Your home screen is full."],
        ["her list is not known and may be full: what this device does not know is said first", "loading" as May, true, "Loading your apps…"],
    ])("%s", (_, may, full, said) => {
        expect(cantAdd(may, full)).toBe(said);
    });
});
