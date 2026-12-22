// The "New account" page with the dummy hooks, drawn in happy-dom: what it
// shows, and what it asks of its hooks when a person types and presses.
import { beforeEach, describe, expect, it } from "vitest";

import { type NameRule, why } from "./hooks";
import { type DummyOptions, SAMPLE_RULE, makeDummy } from "./hooks-dummy";
import { cleanName, fits, marksOf, mount, reasonOf } from "./page";

const settle = async () => {
    for (let i = 0; i < 5; i++) await new Promise((done) => setTimeout(done, 0));
};
const open = async (options: DummyOptions = {}) => {
    const root = document.createElement("main");
    document.body.replaceChildren(root);
    const hooks = makeDummy(options);
    const mounted = mount(root, hooks);
    await settle();
    const q = <T extends HTMLElement = HTMLElement>(selector: string) => root.querySelector<T>(selector);
    const type = (typed: string) => {
        const input = q<HTMLInputElement>("#handle")!;
        input.value = typed;
        input.dispatchEvent(new Event("input", { bubbles: true }));
    };
    const press = async (selector: string) => {
        q(selector)!.click();
        await settle();
    };
    return { root, hooks, q, type, press, mounted };
};
/** What the page says outside Details. */
const said = (root: HTMLElement) => {
    const copy = root.cloneNode(true) as HTMLElement;
    copy.querySelectorAll("details").forEach((details) => details.remove());
    return copy.textContent ?? "";
};

beforeEach(() => document.body.replaceChildren());

describe("the name, as it is typed", () => {
    it("is made lower case, with what a name may not have dropped", () => {
        expect(cleanName(SAMPLE_RULE, "My_Shop 12!")).toBe("my-shop-12");
        expect(cleanName(SAMPLE_RULE, "Größe#7")).toBe("gre7");
    });
    it("never starts with what the rule reserves, nor has two hyphens in a row", () => {
        expect(cleanName(SAMPLE_RULE, "-shop")).toBe("shop");
        expect(cleanName(SAMPLE_RULE, "x-ray")).toBe("xray");
        expect(cleanName(SAMPLE_RULE, "a--b")).toBe("a-b");
    });
    it("is cut at the rule's longest, whatever that is", () => {
        expect(cleanName(SAMPLE_RULE, "abcdefghijklmnop")).toBe("abcdefghij");
        expect(cleanName({ ...SAMPLE_RULE, max: 5 }, "abcdefghijklmnop")).toBe("abcde");
    });
    it("starts with a letter where the rule says so", () => {
        expect(cleanName({ ...SAMPLE_RULE, firstLetter: true }, "12ab")).toBe("ab");
        expect(cleanName(SAMPLE_RULE, "12ab")).toBe("12ab");
    });
    it("is changed in the field itself: the person fixes nothing", async () => {
        const page = await open();
        page.type("My Shop_12!");
        expect(page.q<HTMLInputElement>("#handle")!.value).toBe("my-shop-12");
    });
});

describe("what a name still needs", () => {
    it("is the rule's own length, and a digit only where the rule asks for one", () => {
        expect(marksOf(SAMPLE_RULE, "shop").map((mark) => [mark.id, mark.met])).toEqual([["length", false]]);
        expect(marksOf(SAMPLE_RULE, "shop").find((mark) => mark.id === "length")!.label).toBe("8–10 characters");
        const other: NameRule = { ...SAMPLE_RULE, min: 4, max: 12, digit: true };
        expect(marksOf(other, "shop").map((mark) => [mark.id, mark.label, mark.met])).toEqual([
            ["length", "4–12 characters", true],
            ["digit", "a digit", false],
        ]);
        expect(fits(other, "shop")).toBe(false);
        expect(fits(other, "shop7")).toBe(true);
    });
    it("keeps the button off until the name fits, by the rule the hooks answer", async () => {
        const page = await open();
        const create = () => page.q<HTMLButtonElement>("#create")!;
        expect(create().disabled).toBe(true);
        page.type("shop");
        expect(create().disabled).toBe(true);
        expect(page.q('[data-mark="length"]')!.dataset.met).toBe("false");
        page.type("shopfront");
        expect(create().disabled).toBe(false);
        expect(page.q('[data-mark="length"]')!.dataset.met).toBe("true");
        page.type("shopfron-");
        expect(create().disabled).toBe(true);

        const short = await open({ rule: { ...SAMPLE_RULE, min: 4, digit: true } });
        short.type("shop");
        expect(short.q<HTMLButtonElement>("#create")!.disabled).toBe(true);
        short.type("shop7");
        expect(short.q<HTMLButtonElement>("#create")!.disabled).toBe(false);
    });
});

// A BUTTON THE PAGE KNOWS WOULD BE REFUSED IS OFF WITH THE REASON SHOWN, at the button. (Found with a name of 6
// letters, "danllc": the button was off and the one thing that said why was a small grey mark under the field.)
describe("why the button is off, said at the button", () => {
    type Page = Awaited<ReturnType<typeof open>>;
    const create = (page: Page) => page.q<HTMLButtonElement>("#create")!;
    const lines = (page: Page) => [...page.root.querySelectorAll<HTMLElement>("#create-why")];

    it("stands right above the button while a name is typed that cannot be sent, once", async () => {
        const page = await open();
        page.type("d");
        page.type("danllc");
        expect(create(page).disabled).toBe(true);
        expect(lines(page)).toHaveLength(1);
        expect(lines(page)[0].nextElementSibling).toBe(create(page));
    });
    it("says which way the length is wrong, with the rule's own number", async () => {
        const page = await open();
        page.type("danllc");
        expect(lines(page).map((line) => line.textContent)).toEqual(["Name too short: 8 characters at least"]);
        const other = await open({ rule: { ...SAMPLE_RULE, min: 12, max: 20 } });
        other.type("danllc");
        expect(lines(other).map((line) => line.textContent)).toEqual(["Name too short: 12 characters at least"]);
        // (Typing cuts a name at the rule's longest: too long is said of a name that came some other way.)
        expect(reasonOf(SAMPLE_RULE, "abcdefghijkl")).toBe("Name too long: 10 characters at most");
    });
    it("says the first other thing a name still needs: a digit, an end that is no hyphen", async () => {
        const digit = await open({ rule: { ...SAMPLE_RULE, digit: true } });
        digit.type("shopfront");
        expect(lines(digit).map((line) => line.textContent)).toEqual(["Name needs a digit"]);
        const page = await open();
        page.type("shopfron-");
        expect(lines(page).map((line) => line.textContent)).toEqual(["Name cannot end with a hyphen"]);
        expect(reasonOf(SAMPLE_RULE, "shop_front")).toBe("Name cannot be written this way");
    });
    it("is not there while nothing is typed: the button is just off", async () => {
        const page = await open();
        expect(create(page).disabled).toBe(true);
        expect(lines(page)).toEqual([]);
        page.type("danllc");
        page.type("");
        expect(create(page).disabled).toBe(true);
        expect(lines(page)).toEqual([]);
    });
    it("is gone when the name can be sent", async () => {
        const page = await open();
        page.type("danllc");
        expect(lines(page)).toHaveLength(1);
        page.type("danllc12");
        expect(create(page).disabled).toBe(false);
        expect(lines(page)).toEqual([]);
    });
    it("is what the button is described by while it is there", async () => {
        const page = await open();
        page.type("danllc");
        const by = create(page).getAttribute("aria-describedby");
        expect(by).toBe(lines(page)[0].id);
        expect(document.getElementById(by!)!.textContent).toBe("Name too short: 8 characters at least");
    });
    it("and the button is described by nothing when it is not there", async () => {
        const page = await open();
        expect(create(page).hasAttribute("aria-describedby")).toBe(false);
        page.type("danllc");
        page.type("danllc12");
        expect(create(page).hasAttribute("aria-describedby")).toBe(false);
        page.type("danllc");
        page.type("");
        expect(create(page).hasAttribute("aria-describedby")).toBe(false);
    });
    it("follows the rule when the page is handed another and draws the form again", async () => {
        const page = await open();
        page.type("shop");
        expect(lines(page).map((line) => line.textContent)).toEqual(["Name too short: 8 characters at least"]);
        page.hooks.setRule({ ...SAMPLE_RULE, min: 6 });
        expect(lines(page).map((line) => line.textContent)).toEqual(["Name too short: 6 characters at least"]);
        expect(create(page).getAttribute("aria-describedby")).toBe("create-why");
        page.hooks.setRule({ ...SAMPLE_RULE, min: 3 });
        expect(lines(page)).toEqual([]);
        expect(create(page).disabled).toBe(false);
    });
    it("leaves the marks under the field as they are", async () => {
        const page = await open();
        page.type("danllc");
        expect([...page.root.querySelectorAll<HTMLElement>("[data-mark]")].map((mark) => [mark.dataset.mark, mark.dataset.met, mark.textContent])).toEqual([["length", "false", "8–10 characters"]]);
    });
});

describe("the owner", () => {
    it("is whoever is signed in, shown as a fact and not as a field", async () => {
        const page = await open({ user: "carol" });
        expect(page.q("#owner")!.textContent).toBe("Owned byC@carol");
        expect(page.root.querySelectorAll("input").length).toBe(1);
        expect(page.q("#owner")!.textContent).not.toContain("alice");
        expect(page.q("#owner input, #owner button, #owner select")).toBeNull();
    });
});

describe("creating", () => {
    it("asks the hooks once for one press, with the name as it stands, and shows the account", async () => {
        const page = await open();
        page.type("Shop Front");
        await page.press("#create");
        expect(page.hooks.calls).toEqual(["create shop-front"]);
        expect(page.q("#created-row")!.dataset.account).toBe("shop-front");
        expect(page.q("#created-row")!.textContent).toContain("@shop-front");
        expect(page.q("#created-row")!.textContent).toContain("Owned by @alice");
        expect(page.q("#handle")).toBeNull();
    });
    it("sends nothing for a name that does not fit, however it is asked", async () => {
        const page = await open();
        page.type("shop");
        page.q<HTMLFormElement>("#new-account")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
        await settle();
        expect(page.hooks.calls).toEqual([]);
    });
    it("is not asked again while one is on its way", async () => {
        const page = await open({ hold: true });
        page.type("shopfront");
        page.q<HTMLFormElement>("#new-account")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
        await settle();
        expect(page.q<HTMLButtonElement>("#create")!.disabled).toBe(true);
        expect(page.q("#create")!.textContent).toBe("Creating…");
        page.q<HTMLFormElement>("#new-account")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
        await settle();
        expect(page.hooks.calls).toEqual(["create shopfront"]);
        page.hooks.confirm();
        await settle();
        expect(page.q("#created-row")).not.toBeNull();
    });
    // FOUND ON A NODE: a plugin's refusal travels as `kind: words`, and the page said "chain: The name ... is already
    // taken." The sample hooks now refuse as the plugin does; only a kind is taken off.
    it("says a failure's words without the kind they travel with, and takes nothing else off", () => {
        expect(why(new Error("declined: You chose not to send it."))).toBe("You chose not to send it.");
        expect(why(new Error("ourteam12: you are not one of its people"))).toBe("ourteam12: you are not one of its people");
        expect(why(new Error("Sign in first."))).toBe("Sign in first.");
    });
    it("says a taken name where the name is, keeps what was typed, and clears it at the next keystroke", async () => {
        const page = await open({ taken: ["bobsmith1"] });
        page.type("bobsmith1");
        await page.press("#create");
        expect(page.q("#problem")!.textContent).toBe("The name bobsmith1 is already taken. Choose another.");
        expect(page.q<HTMLInputElement>("#handle")!.value).toBe("bobsmith1");
        expect(page.q("#handle")!.getAttribute("aria-invalid")).toBe("true");
        expect(page.q("#created-row")).toBeNull();
        page.type("bobsmith2");
        expect(page.q("#problem")).toBeNull();
        await page.press("#create");
        expect(page.q("#created-row")!.dataset.account).toBe("bobsmith2");
    });
    it("says the network's own refusal as it is", async () => {
        const page = await open({ sendFails: () => "The network did not take it: alice has too little to pay for it." });
        page.type("shopfront");
        await page.press("#create");
        expect(page.q("#problem")!.textContent).toBe("The network did not take it: alice has too little to pay for it.");
    });
});

describe("what is watched", () => {
    it("lists the accounts the person owns as they are handed over: one being made is marked until the network has it", async () => {
        const page = await open({ owned: ["corner-shop"], hold: true });
        const rows = () => [...page.root.querySelectorAll<HTMLElement>("[data-owned]")].map((row) => `${row.dataset.owned} ${row.dataset.pending}`);
        expect(rows()).toEqual(["corner-shop false"]);
        page.type("shopfront");
        await page.press("#create");
        expect(rows()).toEqual(["corner-shop false", "shopfront true"]);
        expect(page.q('[data-owned="shopfront"] button')).toBeNull();
        page.hooks.confirm();
        await settle();
        expect(rows()).toEqual(["corner-shop false", "shopfront false"]);
        expect(page.q('[data-owned="shopfront"] button')!.textContent).toBe("Switch");
    });
    it("takes a refused one out of the list again, and says why at the name", async () => {
        const page = await open({ hold: true });
        page.type("shopfront");
        await page.press("#create");
        expect(page.q('[data-owned="shopfront"]')).not.toBeNull();
        page.hooks.refuse("The network did not take it.");
        await settle();
        expect(page.q('[data-owned="shopfront"]')).toBeNull();
        expect(page.q("#problem")!.textContent).toBe("The network did not take it.");
        expect(page.q<HTMLInputElement>("#handle")!.value).toBe("shopfront");
    });
    it("follows the rule when it is handed another, keeping what is typed", async () => {
        const page = await open();
        page.type("shop");
        expect(page.q<HTMLButtonElement>("#create")!.disabled).toBe(true);
        page.hooks.setRule({ ...SAMPLE_RULE, min: 3 });
        expect(page.q<HTMLInputElement>("#handle")!.value).toBe("shop");
        expect(page.q<HTMLButtonElement>("#create")!.disabled).toBe(false);
    });
    it("lists nothing where the hooks watch no such list, and still shows what the press made", async () => {
        const page = await open({ listsOwned: false, owned: ["corner-shop"] });
        expect(page.q("[data-owned]")).toBeNull();
        page.type("shopfront");
        await page.press("#create");
        expect(page.q("#created-row")!.dataset.account).toBe("shopfront");
    });
    it("closes its watches when it is taken away", async () => {
        const page = await open();
        expect(page.hooks.watching()).toBe(2);
        page.mounted.stop();
        expect(page.hooks.watching()).toBe(0);
    });
});

describe("after it is made", () => {
    it("one button asks the dock to go on as the account, once", async () => {
        const page = await open();
        page.type("shopfront");
        await page.press("#create");
        expect(page.q("#switch")!.textContent).toBe("Switch to it");
        await page.press("#switch");
        expect(page.hooks.calls).toEqual(["create shopfront", "switch shopfront"]);
        // The page is then the account's: a new form, owned by it.
        expect(page.q("#owner")!.textContent).toContain("@shopfront");
    });
    it("shows the account and no such button where the hooks cannot ask the dock", async () => {
        const page = await open({ canSwitch: false });
        page.type("shopfront");
        await page.press("#create");
        expect(page.q("#created-row")!.dataset.account).toBe("shopfront");
        expect(page.q("#switch")).toBeNull();
    });
    it("another can be made", async () => {
        const page = await open();
        page.type("shopfront");
        await page.press("#create");
        await page.press("#another");
        expect(page.q<HTMLInputElement>("#handle")!.value).toBe("");
    });
});

describe("nobody signed in", () => {
    it("has the sign-in press and no form", async () => {
        const page = await open({ user: "" });
        expect(page.q("#handle")).toBeNull();
        await page.press("#sign-in");
        expect(page.hooks.calls).toEqual(["sign-in"]);
    });
    it("drops what was typed and made when the account changes", async () => {
        const page = await open();
        page.type("shopfront");
        page.hooks.become("carol");
        await settle();
        expect(page.q<HTMLInputElement>("#handle")!.value).toBe("");
        expect(page.q("#owner")!.textContent).toContain("@carol");
    });
});

describe("every screen", () => {
    it("has at most one primary action, every control named, and no word of what things are made of outside Details", async () => {
        const INSIDE = /auth[- ]?delg|auth service|transaction|threshold|weight|newAccount|plugin|pssz/i;
        const check = (root: HTMLElement, screen: string) => {
            expect(root.querySelectorAll("button.primary").length, screen).toBeLessThanOrEqual(1);
            expect(said(root), screen).not.toMatch(INSIDE);
            for (const control of root.querySelectorAll("button, input")) expect((control.textContent || control.getAttribute("aria-label") || "").trim(), screen).not.toBe("");
        };
        const out = await open({ user: "" });
        check(out.root, "signed out");
        const page = await open({ taken: ["bobsmith1"] });
        check(page.root, "empty");
        expect(page.root.querySelectorAll("button.primary").length).toBe(1);
        page.type("bobsmith1");
        await page.press("#create");
        check(page.root, "name taken");
        page.type("shopfront");
        await page.press("#create");
        check(page.root, "made");
        expect(page.root.querySelectorAll("button.primary").length).toBe(1);
    });
});
