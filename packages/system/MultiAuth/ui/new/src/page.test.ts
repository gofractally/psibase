// What the app's first page is built with (page.ts, and the words of a failure in hooks.ts): how somebody typed
// becomes a name, how many approve, whether a draft can be asked for and the first thing in its way, and how an
// element, a drawing and an account's handle are made. No page is drawn here: the views' own tests do that.
import { describe, expect, it } from "vitest";

import { why } from "./hooks";
import { SAMPLE_RULE } from "./hooks-dummy";
import { clampNeeded, cleanPerson, el, fits, handle, icon, majority, reasonOf, sendable } from "./page";

const draft = (name: string, people = ["alice"], needed = 1) => ({ name, people, needed });

describe("somebody typed", () => {
    it("is made a name as it is typed: small letters, no @ in front, a space or an underscore a hyphen, and nothing a name cannot have", () => {
        expect.soft(["@Bob Smith!", "@@carol_3", "DAVE", "é.rin"].map((typed) => cleanPerson(SAMPLE_RULE, typed))).toEqual(["bob-smith", "carol-3", "dave", "rin"]);
        // (Only the characters are the rule's: an account that exists may be shorter than a new one may be.)
        expect.soft(cleanPerson(SAMPLE_RULE, "bob")).toBe("bob");
        // (Where a name has no hyphen, a space is nothing.)
        expect.soft(cleanPerson({ ...SAMPLE_RULE, allowed: "abc" }, "a b_c-d")).toBe("abc");
    });
});

describe("how many approve", () => {
    it("is more than half where the person has not said", () => {
        expect([0, 1, 2, 3, 4, 5, 6].map(majority)).toEqual([0, 1, 2, 2, 3, 3, 4]);
    });

    it("is kept between 1 and the people there are (0 of nobody)", () => {
        expect([clampNeeded(3, 2), clampNeeded(0, 2), clampNeeded(-4, 3), clampNeeded(2, 5), clampNeeded(1, 0), clampNeeded(5, 0)]).toEqual([2, 1, 1, 2, 0, 0]);
    });
});

describe("a name", () => {
    it("fits when it is what typing leaves and has what the rule asks: its length, a digit where one is asked, no hyphen at its end", () => {
        expect.soft(["ourteam12", "our-team", "a".repeat(24)].map((name) => fits(SAMPLE_RULE, name))).toEqual([true, true, true]);
        expect.soft(["", "team", "a".repeat(25), "Our_Team", "our team", "ourteam1-"].map((name) => fits(SAMPLE_RULE, name))).toEqual([false, false, false, false, false, false]);
        expect.soft(["ourteams", "ourteam1"].map((name) => fits({ ...SAMPLE_RULE, digit: true }, name))).toEqual([false, true]);
    });
});

describe("a draft", () => {
    it("can be asked for with a name that fits, somebody in it once each, the account not among them, and a whole number of them to approve", () => {
        expect.soft(sendable(SAMPLE_RULE, draft("ourteam12"))).toBe(true);
        expect.soft(sendable(SAMPLE_RULE, draft("ourteam12", ["alice", "bob"], 2))).toBe(true);
        expect.soft(
            [draft("team"), draft("ourteam12", [], 0), draft("ourteam12", ["alice", "bob"], 3), draft("ourteam12", ["alice", "bob"], 0), draft("ourteam12", ["alice", "bob"], 1.5), draft("ourteam12", ["alice", "alice"], 1), draft("ourteam12", ["alice", "ourteam12"], 1)].map((one) =>
                sendable(SAMPLE_RULE, one),
            ),
        ).toEqual(Array(7).fill(false));
    });

    it("has no reason where nothing is typed, or where it can be asked for", () => {
        expect([reasonOf(SAMPLE_RULE, draft("", [], 0)), reasonOf(SAMPLE_RULE, draft("ourteam12"))]).toEqual(["", ""]);
    });

    it("says which way the name's length is wrong, with the rule's own number", () => {
        expect.soft([reasonOf(SAMPLE_RULE, draft("team")), reasonOf(SAMPLE_RULE, draft("a".repeat(25)))]).toEqual(["Name too short: 8 characters at least", "Name too long: 24 characters at most"]);
        const other = { ...SAMPLE_RULE, min: 5, max: 9 };
        expect.soft([reasonOf(other, draft("team")), reasonOf(other, draft("a".repeat(10))), reasonOf(other, draft("teams"))]).toEqual(["Name too short: 5 characters at least", "Name too long: 9 characters at most", ""]);
    });

    it("says the first other thing a name still needs: a digit, an end that is no hyphen, or that it cannot be written so", () => {
        expect.soft(reasonOf({ ...SAMPLE_RULE, digit: true }, draft("ourteams"))).toBe("Name needs a digit");
        expect.soft(reasonOf(SAMPLE_RULE, draft("ourteam1-"))).toBe("Name cannot end with a hyphen");
        expect.soft(reasonOf(SAMPLE_RULE, draft("our_team"))).toBe("Name cannot be written this way");
        // (The length first, where both are wrong.)
        expect.soft(reasonOf({ ...SAMPLE_RULE, digit: true }, draft("team"))).toBe("Name too short: 8 characters at least");
    });

    it("says what is wrong with the people and the number once the name fits, the name's own first", () => {
        expect.soft(reasonOf(SAMPLE_RULE, draft("ourteam12", ["alice", "ourteam12"], 1))).toBe("The account cannot be one of its own people");
        expect.soft(reasonOf(SAMPLE_RULE, draft("ourteam12", ["alice", "bob", "bob"], 1))).toBe("Somebody is named twice");
        expect.soft(reasonOf(SAMPLE_RULE, draft("ourteam12", [], 0))).toBe("Nobody is in it");
        expect.soft(reasonOf(SAMPLE_RULE, draft("ourteam12", ["alice", "bob"], 3))).toBe("Approvals needed: 1 to 2");
        expect.soft(reasonOf(SAMPLE_RULE, draft("team", [], 0))).toBe("Name too short: 8 characters at least");
    });
});

describe("a failure's words", () => {
    it("are said without the kind they travel with, and nothing else is taken off", () => {
        expect.soft(why(new Error("declined: You chose not to send it."))).toBe("You chose not to send it.");
        expect.soft(why(new Error("chain: The name ourteam12 is already taken. Choose another."))).toBe("The name ourteam12 is already taken. Choose another.");
        // (Words that begin with an account's name and a colon stay whole.)
        expect.soft(why(new Error("ourteam12: you are not one of its people"))).toBe("ourteam12: you are not one of its people");
        expect.soft(why(new Error("Sign in first."))).toBe("Sign in first.");
        expect.soft(why("It ended.")).toBe("It ended.");
    });
});

describe("what a view is made of", () => {
    it("an element has the attributes it is given (a plain yes is there with no value, a no and what is not said are not there) and its children in order, what is nothing left out", () => {
        const inner = document.createElement("b");
        const made = el("button", { class: "small", id: "x", disabled: true, hidden: false, title: undefined, "aria-label": "" }, "one", null, inner, false, undefined, "two");
        expect.soft([made.tagName, made.getAttributeNames().sort(), made.getAttribute("class"), made.getAttribute("disabled"), made.getAttribute("aria-label")]).toEqual(["BUTTON", ["aria-label", "class", "disabled", "id"], "small", "", ""]);
        expect.soft([...made.childNodes].map((child) => (child === inner ? "<b>" : child.textContent))).toEqual(["one", "<b>", "two"]);
    });

    it("a drawing is one path in a 24 by 24 field, named for its place and not said to somebody who hears the page", () => {
        const drawn = icon("M1 2h3", "chevron");
        expect.soft([drawn.namespaceURI, drawn.getAttribute("viewBox"), drawn.getAttribute("class"), drawn.getAttribute("aria-hidden")]).toEqual(["http://www.w3.org/2000/svg", "0 0 24 24", "icon chevron", "true"]);
        expect.soft([...drawn.children].map((part) => [part.namespaceURI, part.tagName, part.getAttribute("d")])).toEqual([["http://www.w3.org/2000/svg", "path", "M1 2h3"]]);
    });

    it("an account is written with its @", () => {
        const written = handle("savings2");
        expect([written.tagName, written.className, written.textContent]).toEqual(["SPAN", "account-name", "@savings2"]);
    });
});
