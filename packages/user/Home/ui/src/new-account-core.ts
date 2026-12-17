// "NEW ACCOUNT": the dock's own page that makes an account OWNED BY the person's account. The rules of the page, with
// no page in them: what a typed name becomes, what is said of it, when the one button may be pressed, what a refusal
// says, and what stands after it is made. (new-account.ts draws it; new-account-hooks.ts asks the network.)
//
// NOTHING OF THE NAME'S RULE IS WRITTEN HERE. The rule is a set of facts the network answers (`NameRule`), and every
// word and every conversion below is made from those facts: the rule will change (shorter names bought at a market,
// free names with a digit), and this file is not to change with it.

/** The facts of the rule a new account's name follows, as the network answers them. */
export interface NameRule {
    /** The fewest and the most characters. */
    min: number;
    max: number;
    /** Every character a name may have, each once (as typed after lower-casing). */
    allowed: string;
    /** It must start with a letter. */
    firstLetter: boolean;
    /** It may end with a hyphen. */
    lastHyphen: boolean;
    /** It must have a digit somewhere. */
    digit: boolean;
    /** What it may not start with. */
    reserved: readonly string[];
    /** It may have two hyphens in a row. */
    doubleHyphen: boolean;
}

/** The longest a rule may say a name is, and the most starts it may set aside: an answer beyond them is no rule. */
const MOST = 64;
/**
 * THE RULE AS THE NETWORK ANSWERED IT, READ STRICTLY: every fact of the right kind, the lengths in order, something
 * to type a name of. Undefined: it is no rule (nothing can be made here; never a rule of the page's own instead).
 */
export const ruleOf = (said: unknown): NameRule | undefined => {
    const of = said as Partial<Record<keyof NameRule, unknown>> | null | undefined;
    if (!of || typeof of !== "object") return undefined;
    const { min, max, allowed, firstLetter, lastHyphen, digit, reserved, doubleHyphen } = of;
    const whole = (n: unknown): n is number => typeof n === "number" && Number.isInteger(n);
    if (!whole(min) || !whole(max) || min < 1 || max < min || max > MOST) return undefined;
    if (typeof allowed !== "string" || !allowed || allowed.length > 2 * MOST || new Set(allowed).size !== [...allowed].length) return undefined;
    if (typeof firstLetter !== "boolean" || typeof lastHyphen !== "boolean" || typeof digit !== "boolean" || typeof doubleHyphen !== "boolean") return undefined;
    if (!Array.isArray(reserved) || reserved.length > MOST || !reserved.every((p) => typeof p === "string" && p.length > 0 && p.length <= MOST)) return undefined;
    return { min, max, allowed, firstLetter, lastHyphen, digit, reserved: [...(reserved as string[])], doubleHyphen };
};

const isLetter = (c: string) => c >= "a" && c <= "z";
const isDigit = (c: string) => c >= "0" && c <= "9";

/**
 * WHAT IS TYPED BECOMES A NAME AS IT IS TYPED: lower case; what a name cannot have (a space, the "@" of a pasted
 * "@name", anything else) is left out; what cannot come first is left out from the front (a digit where a letter
 * must be first; a character that is by itself a start set aside, as a hyphen is); a second hyphen in a row is not
 * entered where two may not stand together; never longer than the longest. The person is never asked to fix any of
 * that.
 */
export const converted = (rule: NameRule, text: string): string => {
    let name = "";
    for (const c of text.toLowerCase()) {
        if (name.length >= rule.max) break;
        if (!rule.allowed.includes(c)) continue;
        if (!name && rule.firstLetter && !isLetter(c)) continue;
        if (!name && rule.reserved.includes(c)) continue;
        if (!rule.doubleHyphen && c === "-" && name.endsWith("-")) continue;
        name += c;
    }
    return name;
};

/** What a name still lacks; in the order it is said (one thing at a time). */
export type NameState = { is: "empty" } | { is: "reserved"; prefix: string } | { is: "short"; more: number } | { is: "hyphen" } | { is: "doubled" } | { is: "digit" } | { is: "ok" };

export const stateOf = (rule: NameRule, name: string): NameState => {
    if (!name) return { is: "empty" };
    const prefix = rule.reserved.find((p) => name.startsWith(p));
    if (prefix !== undefined) return { is: "reserved", prefix };
    if (name.length < rule.min) return { is: "short", more: rule.min - name.length };
    if (!rule.lastHyphen && name.endsWith("-")) return { is: "hyphen" };
    if (!rule.doubleHyphen && name.includes("--")) return { is: "doubled" };
    if (rule.digit && ![...name].some(isDigit)) return { is: "digit" };
    return { is: "ok" };
};

/** The rule in a line, for an empty field: how long, and of what. */
export const ruleWords = (rule: NameRule): string => {
    const kinds = [[...rule.allowed].some(isLetter) ? "letters" : "", [...rule.allowed].some(isDigit) ? "numbers" : "", rule.allowed.includes("-") ? "hyphens" : ""].filter(Boolean);
    const of = kinds.length > 1 ? `${kinds.slice(0, -1).join(", ")} and ${kinds[kinds.length - 1]}` : (kinds[0] ?? "");
    const long = rule.min === rule.max ? `${rule.min} characters` : `${rule.min} to ${rule.max} characters`;
    return `${long}${of ? `: ${of}` : ""}.${rule.digit ? " At least one number." : ""}`;
};

/** What is said under the field for each state: what to do next, never that something is wrong. */
export const stateWords = (rule: NameRule, state: NameState): string => {
    switch (state.is) {
        case "empty":
            return ruleWords(rule);
        case "reserved":
            return `Names starting with “${state.prefix}” are set aside. Try a different start.`;
        case "short":
            return state.more === 1 ? "1 more character" : `${state.more} more characters`;
        case "hyphen":
            return "Add a letter or number after the hyphen";
        case "doubled":
            return "Use one hyphen at a time";
        case "digit":
            return "Add a number";
        case "ok":
            return "";
    }
};

/** An example of what is typed, that follows the rule (the field's placeholder: an example, never a description). */
export const exampleFor = (rule: NameRule): string => {
    const tries = ["sunny-day7", "maple-42", "kiwi7", "river-stone-9", "a1"];
    return tries.find((t) => converted(rule, t) === t && stateOf(rule, t).is === "ok") ?? "";
};

/** What the network answered a press of "Create account": made; it could not be asked at all; it said no, in its words; nothing came back. */
export type Created = { ok: true } | { ok: false; why: "unavailable" } | { ok: false; why: "silent" } | { ok: false; why: "refused"; raw: string };

/** A refusal as the page says it: a plain line, and the network's own words behind "Details". */
export interface Refusal {
    kind: "taken" | "rule" | "fuel" | "silent" | "other";
    line: string;
    /** The service's own words, exactly; empty where it gave none. */
    details: string;
}

/** Words of how it is built: a refusal that has one is not a sentence for a person. */
const PLUMBING = /plugin|transaction|service|abort|action|sender|\bauth|\bwasm|\bkey\b|error|exception|schema|query|http|\bnode\b|panic/i;
/**
 * WHETHER A REFUSAL IS A SENTENCE WRITTEN FOR A PERSON (the owning service's own: "The name shop-2026 is already
 * taken. Choose another."): it starts with a capital, ends as a sentence does, is short, and has no mark or word
 * of how it is built. Such a sentence IS the reason the page says, in front; anything else stays behind "Details".
 */
export const isSentence = (raw: string): boolean => raw.length <= 200 && /^[A-Z][^{}_:;<>()[\]\\/=|`]*[.!?]$/.test(raw) && !PLUMBING.test(raw);

export const refusalOf = (answer: Exclude<Created, { ok: true } | { why: "unavailable" }>): Refusal => {
    if (answer.why === "silent") return { kind: "silent", line: "No answer yet. Check your roles before trying again.", details: "" };
    const raw = answer.raw;
    const taken = /already exists|already taken|is taken/i.test(raw);
    // (The service's own sentence is the line: it is not said a second time behind "Details".)
    if (isSentence(raw)) return { kind: taken ? "taken" : "other", line: raw, details: "" };
    if (taken) return { kind: "taken", line: "That one is taken. Try another.", details: raw };
    if (/fuel|resource|insufficient|not enough|billing/i.test(raw)) return { kind: "fuel", line: "You don’t have enough fuel to create it.", details: raw };
    if (/invalid|must |may not|cannot|can't|too short|too long|character|hyphen|prefix|length/i.test(raw)) return { kind: "rule", line: "That one can’t be used. Try another.", details: raw };
    return { kind: "other", line: "It could not be created.", details: raw };
};

/** Said where the network cannot be asked to make one: never a made-up success. */
export const NOT_AVAILABLE = "Not available on this network yet";

/** The page, as it is now. */
export interface Model {
    /** The rule, once answered; "unavailable": the network cannot say one (nothing can be made here). */
    rule: NameRule | "unavailable" | undefined;
    /** The name as converted. */
    name: string;
    /** Whether that name is taken, asked while typing: undefined, not asked or could not be: nothing is said. */
    taken: boolean | undefined;
    phase: "form" | "creating" | "created" | "unavailable";
    refusal?: Refusal;
    /** After "Use <name>": it could not be entered yet. */
    notEntered?: boolean;
}

export const START: Model = { rule: undefined, name: "", taken: undefined, phase: "form" };

/** The rule was answered (or cannot be). */
export const withRule = (model: Model, rule: NameRule | undefined): Model => (rule ? { ...model, rule, name: converted(rule, model.name) } : { ...model, rule: "unavailable", phase: "unavailable" });

/** A key was pressed in the field: what it says now. What was known of the name before (taken, a refusal) was about another name. */
export const afterTyping = (model: Model, text: string): Model => {
    if (!model.rule || model.rule === "unavailable" || model.phase !== "form") return model;
    const name = converted(model.rule, text);
    return name === model.name ? model : { ...model, name, taken: undefined, refusal: undefined };
};

/** Whether to ask if the name is taken: only a name that could be made. */
export const mayAskTaken = (model: Model): boolean => !!model.rule && model.rule !== "unavailable" && model.phase === "form" && stateOf(model.rule, model.name).is === "ok" && model.taken === undefined;

/** The answer to "is `name` taken": kept only if it is still the name in the field. */
export const afterTaken = (model: Model, name: string, taken: boolean | undefined): Model => (model.phase === "form" && model.name === name ? { ...model, taken } : model);

/** Whether the one button may be pressed. */
export const mayCreate = (model: Model): boolean => !!model.rule && model.rule !== "unavailable" && model.phase === "form" && model.taken !== true && stateOf(model.rule, model.name).is === "ok";

/** The button was pressed. */
export const creating = (model: Model): Model => (mayCreate(model) ? { ...model, phase: "creating", refusal: undefined } : model);

/** The network answered the press. */
export const afterCreate = (model: Model, answer: Created): Model => {
    if (model.phase !== "creating") return model;
    if (answer.ok) return { ...model, phase: "created", refusal: undefined };
    if (answer.why === "unavailable") return { ...model, phase: "unavailable", refusal: undefined };
    const refusal = refusalOf(answer);
    return { ...model, phase: "form", refusal, taken: refusal.kind === "taken" ? true : model.taken };
};

/** "Use <name>" was pressed and the account could not be entered yet. */
export const afterNotEntered = (model: Model): Model => (model.phase === "created" ? { ...model, notEntered: true } : model);

/** What the page shows: every word of it. */
export type Picture =
    | { show: "waiting"; title: string }
    | { show: "unavailable"; title: string; line: string; plain: string }
    | {
          show: "form";
          title: string;
          /** The field's value, its example, and whether it takes typing. */
          field: { value: string; example: string; label: string; locked: boolean };
          /** The line under the field, and how it is toned. */
          hint: string;
          tone: "plain" | "good" | "stop";
          owned: string;
          cost: string;
          primary: { label: string; enabled: boolean };
          plain: string;
          refusal?: { line: string; details: string };
      }
    | { show: "created"; title: string; line: string; note: string; primary: string; plain: string };

export const TITLE = "New account";

export const picture = (model: Model, owner: string): Picture => {
    if (model.phase === "unavailable" || model.rule === "unavailable") return { show: "unavailable", title: TITLE, line: NOT_AVAILABLE, plain: "Done" };
    if (!model.rule) return { show: "waiting", title: TITLE };
    if (model.phase === "created")
        return {
            show: "created",
            title: `${model.name} is yours`,
            line: `Owned by @${owner}. You pay for what it does.`,
            note: model.notEntered ? "It isn’t ready to use yet. You’ll find it under Roles in your menu." : "",
            primary: `Use ${model.name}`,
            plain: "Done",
        };
    const state = stateOf(model.rule, model.name);
    const busy = model.phase === "creating";
    // (A refusal says its own line: the line under the field does not say it a second time.)
    const hint = state.is !== "ok" ? stateWords(model.rule, state) : model.refusal ? "" : model.taken === true ? "That one is taken. Try another." : model.taken === false ? "Available" : "";
    return {
        show: "form",
        title: TITLE,
        field: { value: model.name, example: exampleFor(model.rule), label: "What to call it", locked: busy },
        hint,
        tone: state.is !== "ok" || model.refusal ? "plain" : model.taken === true ? "stop" : model.taken === false ? "good" : "plain",
        owned: `Owned by @${owner}. You pay for what it does.`,
        cost: "You pay the usual cost of sending it.",
        primary: { label: busy ? "Creating…" : "Create account", enabled: mayCreate(model) },
        plain: "Cancel",
        ...(model.refusal ? { refusal: { line: model.refusal.line, details: model.refusal.details } } : {}),
    };
};
