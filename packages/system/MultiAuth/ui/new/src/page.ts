// WHAT THE APP'S FIRST PAGE IS BUILT WITH, and no page itself: how an element and a drawing are made, how an
// account is written, and what a name, the people and the number of a new account must be before it can be asked
// for. The views are welcome.ts, making.ts and separate.ts; app.ts puts them together.
//
// NOTHING TYPED IS THE PERSON'S TO FIX: a name is made into what a name may be as it is typed (the library's
// `cleanName`, common-lib `typed-name.ts`; `cleanPerson` for somebody added), by the facts of the rule the hooks
// answer and by no number or letter of this file's own.
//
// A BUTTON THAT IS OFF SAYS WHY, AT THE BUTTON: `reasonOf` is the first thing in the way of a draft with a name
// typed, in one short line (the name's own by the facts of the rule). Nothing typed: the button is just off, and
// there is no line.
import { cleanName } from "../../../../../user/CommonApi/common/packages/common-lib/src/typed-name";

import type { Draft, NameRule } from "./hooks";

type Mark = { id: "length" | "digit" | "end"; met: boolean };
/** What a name must have that typing alone cannot give it, each with whether `name` has it. */
const marksOf = (rule: NameRule, name: string): Mark[] => {
    const length = [...name].length;
    const marks: Mark[] = [{ id: "length", met: length >= rule.min && length <= rule.max }];
    if (rule.digit) marks.push({ id: "digit", met: /[0-9]/.test(name) });
    // (Only when it is so: a name being typed passes through it.)
    if (!rule.lastHyphen && name.endsWith("-")) marks.push({ id: "end", met: false });
    return marks;
};
/** Whether `name` can be sent: it is what `cleanName` leaves, and every mark is met. */
export const fits = (rule: NameRule, name: string): boolean => !!name && cleanName(rule, name) === name && marksOf(rule, name).every((mark) => mark.met);

export type Child = Node | string | null | undefined | false;
export const el = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Record<string, string | boolean | undefined> = {}, ...children: Child[]): HTMLElementTagNameMap[K] => {
    const made = document.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) {
        if (value === undefined || value === false) continue;
        made.setAttribute(name, value === true ? "" : value);
    }
    made.append(...children.filter((child): child is Node | string => child !== null && child !== undefined && child !== false));
    return made;
};
const SVG = "http://www.w3.org/2000/svg";
/** A drawing: one path, in the ink of where it stands. */
export const icon = (path: string, name: string): SVGElement => {
    const made = document.createElementNS(SVG, "svg");
    made.setAttribute("viewBox", "0 0 24 24");
    made.setAttribute("aria-hidden", "true");
    made.setAttribute("class", `icon ${name}`);
    const drawn = document.createElementNS(SVG, "path");
    drawn.setAttribute("d", path);
    made.append(drawn);
    return made;
};
export const CROSS = "M18.3 7.1 16.9 5.7 12 10.6 7.1 5.7 5.7 7.1l4.9 4.9-4.9 4.9 1.4 1.4 4.9-4.9 4.9 4.9 1.4-1.4-4.9-4.9 4.9-4.9Z";
export const CHECK = "M9.2 16.6 4.9 12.3l-1.5 1.5 5.8 5.8L21 7.8l-1.5-1.5L9.2 16.6Z";
export const handle = (name: string) => el("span", { class: "account-name" }, `@${name}`);

/** Somebody's name as it is typed: an account that exists may be shorter than a new one may be, so only the characters are the rule's. */
export const cleanPerson = (rule: NameRule, typed: string): string =>
    [...typed.toLowerCase().replace(/^@+/, "")]
        .map((c) => (!rule.allowed.includes(c) && (c === " " || c === "_") && rule.allowed.includes("-") ? "-" : c))
        .filter((c) => rule.allowed.includes(c))
        .join("");
/** How many approve where the person has not said: more than half. */
export const majority = (people: number): number => (people ? Math.floor(people / 2) + 1 : 0);
/** N kept inside 1..M (0 of nobody). */
export const clampNeeded = (needed: number, people: number): number => Math.max(Math.min(needed, people), Math.min(1, people));
/** Whether the draft can be sent. (That whoever makes it is among its people is the form's: their row has no remove.) */
export const sendable = (rule: NameRule, draft: Draft): boolean =>
    fits(rule, draft.name) && draft.people.length >= 1 && new Set(draft.people).size === draft.people.length && !draft.people.includes(draft.name) && Number.isInteger(draft.needed) && draft.needed >= 1 && draft.needed <= draft.people.length;

/**
 * WHY A DRAFT WITH A NAME TYPED CANNOT BE SENT, in one short line for the button it keeps off: the first thing in
 * the way, the name's own by the facts of the rule. "": no name is typed (the button is just off), or it can be sent.
 */
export const reasonOf = (rule: NameRule, draft: Draft): string => {
    const name = draft.name;
    if (!name || sendable(rule, draft)) return "";
    if (!fits(rule, name)) {
        const missing = marksOf(rule, name).find((mark) => !mark.met);
        if (missing?.id === "length") return [...name].length < rule.min ? `Name too short: ${rule.min} characters at least` : `Name too long: ${rule.max} characters at most`;
        if (missing?.id === "digit") return "Name needs a digit";
        if (missing?.id === "end") return "Name cannot end with a hyphen";
        // (Every mark is met, and it is still not what typing leaves: the rule changed under what was typed.)
        return "Name cannot be written this way";
    }
    if (draft.people.includes(name)) return "The account cannot be one of its own people";
    if (new Set(draft.people).size !== draft.people.length) return "Somebody is named twice";
    if (!draft.people.length) return "Nobody is in it";
    return `Approvals needed: 1 to ${draft.people.length}`;
};
