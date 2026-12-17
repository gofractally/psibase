import { describe, expect, it } from "vitest";
import { WORDS_A_MANAGER_READS } from "../../../CommonApi/common/packages/common-lib/src/quiet-field";
import { type Model, type NameRule, NOT_AVAILABLE, START, afterCreate, afterTaken, afterTyping, converted, creating, exampleFor, mayAskTaken, mayCreate, picture, isSentence, refusalOf, ruleOf, ruleWords, stateOf, stateWords, withRule } from "./new-account-core";
import { DUMMY_RULE, connectNewAccount, dummyNewAccount, newAccount } from "./new-account-hooks";
import { nameField, pageOf } from "./new-account";
import { viewOf } from "../../../Supervisor/ui/src/host/shell";

const TODAY = DUMMY_RULE;
/** The rule as it is to become: shorter, and with a digit. Nothing of the page may be written for one rule. */
const MARKET: NameRule = { ...TODAY, min: 4, max: 12, digit: true };
const form = (model: Model, owner = "alice") => {
    const p = picture(model, owner);
    if (p.show !== "form") throw new Error(`the page shows ${p.show}`);
    return p;
};
const typing = (rule: NameRule, text: string) => afterTyping(withRule(START, rule), text);
/** Every promise settled. */
const settled = async () => {
    for (let i = 0; i < 8; i++) await Promise.resolve();
};

describe("what is typed becomes a name as it is typed", () => {
    it("capitals are made small, spaces and what a name cannot have are left out", () => {
        expect(converted(TODAY, "My Shop 42")).toBe("myshop42");
        expect(converted(TODAY, "café_bar!")).toBe("cafbar");
    });
    it("a pasted “@name” loses its mark, and what cannot come first is left out from the front only", () => {
        expect(converted(TODAY, "@bob-shop1")).toBe("bob-shop1");
        expect(converted(TODAY, "42-shop-9")).toBe("shop-9");
        expect(converted({ ...TODAY, firstLetter: false }, "42-shop-9")).toBe("42-shop-9");
    });
    it("never longer than the rule's longest, whatever that is", () => {
        expect(converted(TODAY, "abcdefghijklmnop")).toBe("abcdefghij");
        expect(converted(MARKET, "abcdefghijklmnop")).toBe("abcdefghijkl");
    });
    it("the page's field holds the converted text", () => {
        expect(form(typing(TODAY, " @My Shop-42 ")).field.value).toBe("myshop-42");
    });
});

describe("what is said of a name follows the rule's facts", () => {
    it("too short: how many more, by the rule's own least", () => {
        expect(stateWords(TODAY, stateOf(TODAY, "shop1"))).toBe("3 more characters");
        expect(stateWords(TODAY, stateOf(TODAY, "shopshp"))).toBe("1 more character");
        expect(stateWords(MARKET, stateOf(MARKET, "sh"))).toBe("2 more characters");
        expect(stateOf(MARKET, "shop1")).toEqual({ is: "ok" });
    });
    it("an empty field says the rule, made from its facts", () => {
        expect(form(typing(TODAY, "")).hint).toBe("8 to 10 characters: letters, numbers and hyphens.");
        expect(ruleWords(MARKET)).toBe("4 to 12 characters: letters, numbers and hyphens. At least one number.");
        expect(ruleWords({ ...TODAY, min: 6, max: 6, allowed: "abcdefghijklmnopqrstuvwxyz" })).toBe("6 characters: letters.");
    });
    it("a digit is asked for only where the rule requires one", () => {
        expect(stateOf(TODAY, "shopshop")).toEqual({ is: "ok" });
        expect(stateWords(MARKET, stateOf(MARKET, "shop"))).toBe("Add a number");
        expect(stateOf(MARKET, "shop7")).toEqual({ is: "ok" });
    });
    it("a start that is set aside is said as soon as it is typed, by the rule's own list", () => {
        expect(stateWords(TODAY, stateOf(TODAY, "x-a"))).toBe("Names starting with “x-” are set aside. Try a different start.");
        expect(stateOf({ ...TODAY, reserved: [] }, "x-shop-12")).toEqual({ is: "ok" });
        expect(stateOf({ ...TODAY, reserved: ["psi"] }, "psishop12")).toEqual({ is: "reserved", prefix: "psi" });
    });
    it("a hyphen at the end asks for one more, where the rule does not let a name end with one", () => {
        expect(stateWords(TODAY, stateOf(TODAY, "shop-shop-"))).toBe("Add a letter or number after the hyphen");
        expect(stateOf({ ...TODAY, lastHyphen: true }, "shop-shop-")).toEqual({ is: "ok" });
    });
    it("the example in the field is a name the rule takes, and no word a password manager reads", () => {
        for (const rule of [TODAY, MARKET, { ...MARKET, max: 5 }]) {
            const example = exampleFor(rule);
            expect(example).not.toBe("");
            expect(stateOf(rule, example)).toEqual({ is: "ok" });
            expect(converted(rule, example)).toBe(example);
            expect(WORDS_A_MANAGER_READS.test(example)).toBe(false);
        }
    });
});

describe("the one button", () => {
    it("may be pressed only for a name the rule takes that is not known to be taken", () => {
        expect(form(typing(TODAY, "")).primary).toEqual({ label: "Create account", enabled: false });
        expect(form(typing(TODAY, "shop")).primary.enabled).toBe(false);
        expect(form(typing(TODAY, "shop-shop-")).primary.enabled).toBe(false);
        expect(form(typing(TODAY, "x-shop-12")).primary.enabled).toBe(false);
        expect(form(typing(MARKET, "shop")).primary.enabled).toBe(false);
        const ok = typing(TODAY, "shop-2026");
        expect(form(ok).primary.enabled).toBe(true);
        expect(form(afterTaken(ok, "shop-2026", true)).primary.enabled).toBe(false);
        expect(form(afterTaken(ok, "shop-2026", false)).primary.enabled).toBe(true);
    });
    it("not while the making is under way, when the field takes no typing either", () => {
        const busy = creating(typing(TODAY, "shop-2026"));
        expect(form(busy).primary).toEqual({ label: "Creating…", enabled: false });
        expect(form(busy).field.locked).toBe(true);
        expect(afterTyping(busy, "other-name").name).toBe("shop-2026");
    });
    it("no making starts from a name the rule does not take", () => {
        expect(creating(typing(TODAY, "shop")).phase).toBe("form");
        expect(mayCreate(withRule(START, undefined))).toBe(false);
    });
});

describe("whether the name is taken", () => {
    it("is asked only of a name that could be made, and said only of the name still in the field", () => {
        expect(mayAskTaken(typing(TODAY, "shop"))).toBe(false);
        const ok = typing(TODAY, "shop-2026");
        expect(mayAskTaken(ok)).toBe(true);
        expect(form(afterTaken(ok, "shop-2026", true))).toMatchObject({ hint: "That one is taken. Try another.", tone: "stop" });
        expect(form(afterTaken(ok, "shop-2026", false))).toMatchObject({ hint: "Available", tone: "good" });
        // (An answer about a name the person has typed past.)
        expect(form(afterTaken(afterTyping(ok, "shop-2027"), "shop-2026", true)).hint).toBe("");
        // (Typing on forgets what was known of the name before.)
        expect(afterTyping(afterTaken(ok, "shop-2026", true), "shop-2027").taken).toBeUndefined();
    });
    it("where it could not be asked nothing is said, and the button stays", () => {
        const p = form(afterTaken(typing(TODAY, "shop-2026"), "shop-2026", undefined));
        expect(p).toMatchObject({ hint: "", tone: "plain", primary: { enabled: true } });
    });
});

describe("the rule as the owning service says it today", () => {
    // (auth-delg's `name_rule()`: a hyphen is a start set aside, a digit may be first, two hyphens may not stand together.)
    const NOW: NameRule = { min: 8, max: 10, allowed: "abcdefghijklmnopqrstuvwxyz0123456789-", firstLetter: false, lastHyphen: false, digit: false, reserved: ["x-", "-"], doubleHyphen: false };
    // THE FAULT: the second hyphen entered, and the person told to take it out.
    it("a second hyphen in a row is not entered: “Shop--2026” is shop-2026, with nothing for the person to fix", () => {
        expect(converted(NOW, "Shop--2026")).toBe("shop-2026");
        expect(converted(NOW, "a---b----c")).toBe("a-b-c");
        expect(stateOf(NOW, converted(NOW, "Shop--2026"))).toEqual({ is: "ok" });
        expect(form(typing(NOW, "Shop--2026")).primary.enabled).toBe(true);
        // (Where two may stand together, they are entered.)
        expect(converted({ ...NOW, doubleHyphen: true }, "shop--26")).toBe("shop--26");
    });
    // THE FAULT: a hyphen entered first, and the page saying names starting with “-” are set aside.
    it("a character that is by itself a start set aside is not entered first; later it is", () => {
        expect(converted(NOW, "-shop-2026")).toBe("shop-2026");
        expect(converted(NOW, "--@-shop-26")).toBe("shop-26");
        expect(converted({ ...NOW, reserved: ["x-"] }, "-shop-26")).toBe("-shop-26");
        // (A start of more than one character is typed, and said: it cannot be known at its first character.)
        expect(stateOf(NOW, converted(NOW, "x-shop-26"))).toEqual({ is: "reserved", prefix: "x-" });
    });
    it("a digit may be first where no letter must be", () => {
        expect(converted(NOW, "42-shop-9")).toBe("42-shop-9");
        expect(stateOf(NOW, "42-shop-9")).toEqual({ is: "ok" });
    });
    // THE FAULT: a name with two hyphens together passed as one that can be made (it reaches the page by no typing,
    // but the state is the page's last word before the button).
    it("two hyphens together are not a name that can be made, where they may not stand together", () => {
        expect(stateOf(NOW, "shop--2026")).toEqual({ is: "doubled" });
        expect(stateWords(NOW, stateOf(NOW, "shop--2026"))).toBe("Use one hyphen at a time");
        expect(stateOf({ ...NOW, doubleHyphen: true }, "shop--2026")).toEqual({ is: "ok" });
    });
});

describe("a refusal", () => {
    const RAW = "service 'accounts' aborted with message: account already exists";
    it("says a plain line in front and keeps the service's own words behind Details", () => {
        const p = form(afterCreate(creating(typing(TODAY, "shop-2026")), { ok: false, why: "refused", raw: RAW }));
        expect(p.refusal).toEqual({ line: "That one is taken. Try another.", details: RAW });
        // (Nothing of the service's words is on any line in front.)
        const front = [p.title, p.hint, p.owned, p.cost, p.primary.label, p.plain, p.refusal?.line].join(" ");
        expect(front).not.toContain("aborted");
        expect(front).not.toContain("accounts");
        // (The same name is not offered again; another is.)
        expect(p.primary.enabled).toBe(false);
        expect(p.field.locked).toBe(false);
    });
    it("each kind has its own line; one that is not known says only that it could not be made", () => {
        expect(refusalOf({ ok: false, why: "refused", raw: "account already exists" })).toMatchObject({ kind: "taken" });
        expect(refusalOf({ ok: false, why: "refused", raw: "Insufficient resource balance" })).toEqual({ kind: "fuel", line: "You don’t have enough fuel to create it.", details: "Insufficient resource balance" });
        expect(refusalOf({ ok: false, why: "refused", raw: "invalid account name" })).toEqual({ kind: "rule", line: "That one can’t be used. Try another.", details: "invalid account name" });
        expect(refusalOf({ ok: false, why: "refused", raw: "caller is home" })).toEqual({ kind: "other", line: "It could not be created.", details: "caller is home" });
        expect(refusalOf({ ok: false, why: "silent" })).toEqual({ kind: "silent", line: "No answer yet. Check your roles before trying again.", details: "" });
    });
    // THE OWNING SERVICE'S OWN SENTENCES are the reason the person reads, in front. THE FAULTS: the sentence kept
    // behind "Details" under a line of the page's; a refusal with words of how it is built taken for a sentence.
    it("a sentence the service wrote for a person is the line in front, said once", () => {
        const TAKEN = "The name shop-2026 is already taken. Choose another.";
        const p = form(afterCreate(creating(typing(TODAY, "shop-2026")), { ok: false, why: "refused", raw: TAKEN }));
        expect(p.refusal).toEqual({ line: TAKEN, details: "" });
        // (It is known taken: the same name is not offered again.)
        expect(p.primary.enabled).toBe(false);
        for (const sentence of ["The account shop-2026 is being created. Wait for it to finish.", "Only Home may create an account for you here.", "An account name may not have two hyphens in a row."]) expect(refusalOf({ ok: false, why: "refused", raw: sentence })).toEqual({ kind: "other", line: sentence, details: "" });
    });
    it("what is not such a sentence stays behind Details", () => {
        for (const raw of ["service 'accounts' aborted with message: account already exists", "Transaction failed.", "The plugin could not be loaded.", "auth-delg has no client plugin", "caller is home", "Error: x", "A".repeat(199) + ".."]) {
            expect(isSentence(raw), raw).toBe(false);
            expect(refusalOf({ ok: false, why: "refused", raw }).details).toBe(raw);
            expect(refusalOf({ ok: false, why: "refused", raw }).line).not.toBe(raw);
        }
    });
    it("is not a success, and typing another name takes it away", () => {
        const refused = afterCreate(creating(typing(TODAY, "shop-2026")), { ok: false, why: "refused", raw: "nope" });
        expect(picture(refused, "alice").show).toBe("form");
        expect(form(afterTyping(refused, "shop-2027")).refusal).toBeUndefined();
    });
    it("no line in front has a word of the plumbing", () => {
        const all = [form(typing(TODAY, "shop-2026")), form(afterCreate(creating(typing(TODAY, "shop-2026")), { ok: false, why: "refused", raw: "x" }))].flatMap((p) => [p.title, p.hint, p.owned, p.cost, p.primary.label, p.plain, p.refusal?.line ?? ""]);
        for (const line of all) expect(line).not.toMatch(/plugin|transaction|auth-del|debt|owe|IOU/i);
    });
});

describe("after it is made", () => {
    it("the page says whose it is, with one action to use it and a plain way out", () => {
        const made = afterCreate(creating(typing(TODAY, "shop-2026")), { ok: true });
        expect(picture(made, "alice")).toEqual({ show: "created", title: "shop-2026 is yours", line: "Owned by @alice. You pay for what it does.", note: "", primary: "Use shop-2026", plain: "Done" });
    });
    it("the form says who will own it before the press", () => {
        expect(form(typing(TODAY, "shop-2026"), "carol-77").owned).toBe("Owned by @carol-77. You pay for what it does.");
    });
});

describe("where the network cannot make one, the page says so and never pretends", () => {
    it("the dock's own hooks with no supervisor to ask: “Not available”, and nothing is “yours”", async () => {
        connectNewAccount(() => Promise.reject(new Error("no supervisor yet")), () => "alice", () => Promise.reject(new Error("no supervisor yet")));
        let drawn = 0;
        const page = pageOf({ hooks: newAccount, owner: "alice", changed: () => drawn++, enter: () => Promise.resolve(false), later: () => () => undefined });
        await settled();
        // (The rule could not be asked: there is no field to type in, and no rule of the page's own stands in.)
        expect(page.picture()).toEqual({ show: "unavailable", title: "New account", line: NOT_AVAILABLE, plain: "Done" });
        expect(page.typed("shop-2026")).toBe("");
        expect(NOT_AVAILABLE).toBe("Not available on this network yet");
        expect(drawn).toBeGreaterThan(0);
    });
    it("the dock may not ask that app (carry.ts “not asked”), or nobody is known to be signed in: the same", async () => {
        connectNewAccount(() => Promise.reject(new Error("not asked")), () => "alice", () => Promise.resolve(false));
        expect(await newAccount.create("shop-2026")).toEqual({ ok: false, why: "unavailable" });
        let asked = 0;
        connectNewAccount(() => (asked++, Promise.resolve(null)), () => undefined, () => Promise.resolve(false));
        expect(await newAccount.create("shop-2026")).toEqual({ ok: false, why: "unavailable" });
        expect(asked).toBe(0);
    });
    it("a network that cannot say a rule has no field and no button", async () => {
        const page = pageOf({ hooks: dummyNewAccount({ notBuilt: true }), owner: "alice", changed: () => undefined, enter: () => Promise.resolve(false) });
        await settled();
        expect(page.picture().show).toBe("unavailable");
    });
    // THE FAULT: an owner named by the page (the service takes the person in use, and a page cannot name another).
    it("the making is asked once, of the owning service, with the name and nothing else", async () => {
        const asked: unknown[] = [];
        connectNewAccount((app, method, args) => (asked.push([app, method, args]), Promise.resolve(null)), () => "alice", () => Promise.resolve(false));
        expect(await newAccount.create("shop-2026")).toEqual({ ok: true });
        expect(asked).toEqual([["auth-delg", "new_account", { name: "shop-2026" }]]);
    });
    // THE RULE IS THE SERVICE'S ANSWER. THE FAULTS: a rule of the page's own where the service could not be asked or
    // answered something that is no rule; an answer used without being read (a string for a length, a list missing).
    const SAID = { min: 8, max: 10, allowed: "abcdefghijklmnopqrstuvwxyz0123456789-", firstLetter: false, lastHyphen: false, digit: false, reserved: ["x-", "-"], doubleHyphen: false };
    it("the rule is asked of the owning service, of anybody's asking, and is what it answered", async () => {
        const asked: unknown[] = [];
        connectNewAccount((app, method, args) => (asked.push([app, method, args]), Promise.resolve({ ...SAID, more: "a fact this page does not know" })), () => undefined, () => Promise.resolve(false));
        expect(await newAccount.nameRule()).toEqual(SAID);
        expect(asked).toEqual([["auth-delg", "name_rule", {}]]);
    });
    it("where the rule cannot be asked there is none: no rule of the page's own", async () => {
        for (const why of ["no supervisor yet", "not asked", "no answer", "auth-delg has no client plugin"]) {
            connectNewAccount(() => Promise.reject(new Error(why)), () => "alice", () => Promise.resolve(false));
            expect(await newAccount.nameRule()).toBeUndefined();
        }
    });
    it("an answer that is no rule is none: each fact is read", async () => {
        const bad: unknown[] = [null, "rule", [], {}, { ...SAID, min: "8" }, { ...SAID, min: 0 }, { ...SAID, min: 11 }, { ...SAID, max: 8.5 }, { ...SAID, max: 1000 }, { ...SAID, allowed: "" }, { ...SAID, allowed: "aab" }, { ...SAID, allowed: 7 }, { ...SAID, firstLetter: "no" }, { ...SAID, lastHyphen: 0 }, { ...SAID, digit: null }, { ...SAID, doubleHyphen: undefined }, { ...SAID, reserved: "x-" }, { ...SAID, reserved: ["x-", 5] }, { ...SAID, reserved: [""] }];
        for (const said of bad) {
            expect(ruleOf(said), JSON.stringify(said)).toBeUndefined();
            connectNewAccount(() => Promise.resolve(said), () => "alice", () => Promise.resolve(false));
            expect(await newAccount.nameRule(), JSON.stringify(said)).toBeUndefined();
        }
        expect(ruleOf(SAID)).toEqual(SAID);
    });
    it("a page whose rule was no rule has no field and no button", async () => {
        connectNewAccount((_app, method) => Promise.resolve(method === "name_rule" ? { ...SAID, max: "ten" } : null), () => "alice", () => Promise.resolve(false));
        const page = pageOf({ hooks: newAccount, owner: "alice", changed: () => undefined, enter: () => Promise.resolve(false), later: () => () => undefined });
        await settled();
        expect(page.picture().show).toBe("unavailable");
    });
    // THE FAULT: the service asked by its package's name ("auth-delegate"), which is no account: the supervisor's
    // frame refuses a channel that names it (Supervisor host/shell.ts `viewOf`: an app's name is an account's, 10
    // characters at the most), nothing answers, and the page says "No answer yet" for ever (seen on a chain, by walk).
    it("the owning service is asked by a name the supervisor's frame takes for an app: an account's", async () => {
        const asked: string[] = [];
        connectNewAccount((app) => (asked.push(app), Promise.resolve(null)), () => "alice", () => Promise.resolve(false));
        await newAccount.create("shop-2026");
        expect(asked).toHaveLength(1);
        expect(viewOf("home", asked[0])).toEqual({ app: asked[0], shell: "home" });
    });
    it("the service's no is a refusal in its words; no answer in time is neither made nor refused", async () => {
        connectNewAccount(() => Promise.reject(new Error("account already exists")), () => "alice", () => Promise.resolve(false));
        expect(await newAccount.create("shop-2026")).toEqual({ ok: false, why: "refused", raw: "account already exists" });
        connectNewAccount(() => Promise.reject(new Error("no answer")), () => "alice", () => Promise.resolve(false));
        expect(await newAccount.create("shop-2026")).toEqual({ ok: false, why: "silent" });
    });
    it("whether a name exists: the answer, or nothing where it could not be asked", async () => {
        connectNewAccount(() => Promise.resolve(null), () => "alice", (name) => (name === "gone" ? Promise.reject(new Error("could not ask")) : Promise.resolve(name === "alice-2026")));
        expect(await newAccount.exists("alice-2026")).toBe(true);
        expect(await newAccount.exists("shop-2026")).toBe(false);
        expect(await newAccount.exists("gone")).toBeUndefined();
    });
});

describe("the page as it changes", () => {
    const made = (story: Parameters<typeof dummyNewAccount>[0] = {}) => {
        const timers: (() => void)[] = [];
        const hooks = dummyNewAccount(story);
        const entered: string[] = [];
        const page = pageOf({ hooks, owner: "alice", changed: () => undefined, enter: (a) => (entered.push(a), Promise.resolve(story.deaf !== true)), later: (run) => (timers.push(run), () => void timers.splice(timers.indexOf(run), 1)) });
        return { page, hooks, timers, entered, tick: async () => (timers.splice(0).forEach((run) => run()), await settled()) };
    };
    const shown = (page: ReturnType<typeof made>["page"]) => {
        const p = page.picture();
        if (p.show !== "form") throw new Error(`the page shows ${p.show}`);
        return p;
    };
    it("typing is never held for the question: it is asked once, after the last key", async () => {
        const { page, timers, tick } = made();
        await settled();
        page.typed("alice-20");
        page.typed("alice-202");
        expect(page.typed("Alice-2026")).toBe("alice-2026");
        expect(timers.length).toBe(1);
        expect(shown(page).hint).toBe("");
        await tick();
        expect(shown(page)).toMatchObject({ hint: "That one is taken. Try another.", primary: { enabled: false } });
        page.typed("alice-2027");
        await tick();
        expect(shown(page)).toMatchObject({ hint: "Available", primary: { enabled: true } });
    });
    it("a press makes it once, and then it is the person's", async () => {
        const { page, hooks, entered } = made();
        await settled();
        page.typed("shop-2026");
        // (Two presses before the first is answered, and one after: asked of the network once.)
        await Promise.all([page.create(), page.create()]);
        await page.create();
        expect(hooks.pressed).toEqual(["shop-2026"]);
        expect(hooks.made).toEqual(["shop-2026"]);
        expect(page.picture()).toMatchObject({ show: "created", title: "shop-2026 is yours" });
        await page.use();
        expect(entered).toEqual(["shop-2026"]);
    });
    it("a press on a name that is taken, where that could not be asked before: refused, not made", async () => {
        const { page, hooks } = made({ deaf: true, taken: ["shop-2026"] });
        await settled();
        page.typed("shop-2026");
        await page.create();
        expect(hooks.made).toEqual([]);
        expect(shown(page).refusal).toEqual({ line: "That one is taken. Try another.", details: "account already exists" });
    });
    it("“Use” that could not enter it yet says where it will be, and stays", async () => {
        const { page } = made({ deaf: true });
        await settled();
        page.typed("shop-2026");
        await page.create();
        await page.use();
        expect(page.picture()).toMatchObject({ show: "created", note: "It isn’t ready to use yet. You’ll find it under Roles in your menu." });
    });
    it("a page that was left hears nothing more", async () => {
        const { page, hooks } = made();
        await settled();
        page.typed("shop-2026");
        const going = page.create();
        page.left();
        await going;
        expect(hooks.made).toEqual(["shop-2026"]);
        expect(page.picture().show).toBe("form");
    });
});

describe("the field is nobody's sign-in", () => {
    /** An input as far as the helper touches one. */
    const fake = (attrs: Record<string, string>) => ({ attrs, setAttribute: (n: string, v: string) => void (attrs[n] = v), removeAttribute: (n: string) => void delete attrs[n] }) as unknown as HTMLInputElement & { attrs: Record<string, string> };
    it("it has no `name`, an example for a placeholder, and nothing a password manager reads", () => {
        const p = form(typing(TODAY, ""));
        const input = nameField(fake({ name: "username", id: "account-name" }), { example: p.field.example, label: p.field.label });
        expect(input.attrs.name).toBeUndefined();
        expect(input.attrs.id).toBeUndefined();
        expect(input.attrs.placeholder).toBe(p.field.example);
        expect(input.attrs.autocomplete).toBe("off");
        expect(input.attrs["data-1p-ignore"]).toBe("true");
        for (const word of [input.attrs.placeholder, input.attrs["aria-label"]]) expect(WORDS_A_MANAGER_READS.test(word)).toBe(false);
    });
    it("words a manager would read are refused as the field is made", () => {
        expect(() => nameField(fake({}), { example: "account name" })).toThrow();
    });
});
