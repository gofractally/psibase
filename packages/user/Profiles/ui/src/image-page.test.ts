// The page of a person's image (image-page.ts) with the dummy hooks, used as a person uses it: what it shows, and
// what it asks of its hooks. Drawn in happy-dom: no browser, no node, no plugin. The prices are the stand-in's
// (image-price-stand-in.ts), which is what the mock has; the people and the states are the mock's own
// (image-sample.ts).
//
// Each test names what it holds; each was seen to fail from a fault planted in the page, the reckoning or the
// sample (listed in the commit that added it).
import { beforeEach, describe, expect, it } from "vitest";

import { emptyCoin, personCoin } from "../../../CommonApi/common/packages/common-lib/src/person-coin";
import { ROBOT_PARTS } from "../../../CommonApi/common/packages/common-lib/src/robot-parts";

import { costOf, figure } from "./image-cost";
import type { ImageHooks, ImageMine } from "./image-hooks";
import { type ImageDummyOptions, makeImageDummy } from "./image-hooks-dummy";
import { LARGE, OWN, ROW, TYPED, WHY, mountPeople, mountPickName, mountProfile, tidyName } from "./image-page";
import { standInImagePrices } from "./image-price-stand-in";
import { ME, PEOPLE, PICTURES, PROFILE_STATES, SHOW, sampleFor } from "./image-sample";

const PSI = { token: { name: "PSI", coin: "data:image/svg+xml,coin" }, precision: 4 };
const PRICES = standInImagePrices(PSI);
const PICTURE = PICTURES.alice;
const OTHER = PICTURES.carol;

/** Markup as this document writes it back: what a place holds is compared with what the library draws, read the same way. */
const written = (markup: string) => {
    const place = document.createElement("span");
    place.innerHTML = markup;
    return place.innerHTML;
};
/** The shapes of an image, in order: each one's element and what it is filled with. */
const shapes = (image: Element) => [...image.querySelectorAll("svg > *")].map((shape) => `${shape.tagName.toLowerCase()} ${shape.getAttribute("fill") ?? shape.getAttribute("href") ?? ""}`);
/** Lets what was asked for settle (promises), without any timer. */
const settled = async () => {
    for (let i = 0; i < 8; i++) await Promise.resolve();
};

const mounted = (mount: (root: HTMLElement) => () => void) => {
    const root = document.createElement("div");
    document.body.append(root);
    const stop = mount(root);
    const at = <T extends HTMLElement = HTMLElement>(testid: string) => root.querySelector<T>(`[data-testid="${testid}"]`)!;
    return {
        root,
        stop,
        at,
        words: (testid: string) => at(testid).textContent ?? "",
        shown: (testid: string) => !!at(testid) && !at(testid).closest("[hidden]"),
        can: (testid: string) => !at<HTMLButtonElement>(testid).disabled && !at(testid).closest("[hidden]"),
        press: (testid: string) => {
            const target = at<HTMLButtonElement>(testid);
            if (!target) throw new Error(`nothing to press: ${testid}`);
            if (target.disabled || target.closest("[hidden]")) throw new Error(`not to be pressed: ${testid}`);
            target.click();
        },
        type: (testid: string, text: string) => {
            const field = at<HTMLInputElement>(testid);
            if (field.disabled) throw new Error(`off: ${testid}`);
            field.value = text;
            field.dispatchEvent(new Event("input", { bubbles: true }));
        },
        set: (testid: string, checked: boolean) => {
            const box = at<HTMLInputElement>(testid);
            if (box.disabled) throw new Error(`off: ${testid}`);
            box.checked = checked;
            box.dispatchEvent(new Event("change", { bubbles: true }));
        },
    };
};

const profile = (options: Partial<ImageDummyOptions> = {}) => {
    const dummy = makeImageDummy({ paid: PSI, prices: PRICES, mine: { account: ME }, ...options });
    return { dummy, ...mounted((root) => mountProfile(root, dummy.hooks, ROBOT_PARTS)) };
};
const people = (hooks?: ImageHooks) => mounted((root) => mountPeople(root, hooks ?? makeImageDummy({ prices: PRICES, people: PEOPLE }).hooks, ROBOT_PARTS));

beforeEach(() => {
    document.body.innerHTML = "";
});

describe("the people of a list", () => {
    it("each is the library's drawing of their account, as a row and large: the rim, and their robot or their picture", () => {
        const p = people();
        const rows = [...p.at("rows").children];
        const cards = [...p.at("cards").children];
        expect(rows.map((row) => row.getAttribute("data-account"))).toEqual(PEOPLE.map((one) => one.account));
        expect(cards.map((card) => card.getAttribute("data-account"))).toEqual(PEOPLE.map((one) => one.account));
        PEOPLE.forEach((one, i) => {
            const drawn = (size: number) => written(personCoin(one.account, { size, picture: one.picture || undefined, rim: one.rim, robots: ROBOT_PARTS }).svg);
            expect.soft(rows[i].querySelector(".image")!.innerHTML, `${one.account}, a row`).toBe(drawn(ROW));
            expect.soft(cards[i].querySelector(".image")!.innerHTML, `${one.account}, large`).toBe(drawn(LARGE));
            // The place has the image's size before anything is drawn in it.
            expect.soft((rows[i].querySelector(".image") as HTMLElement).style.width).toBe(`${ROW}px`);
            expect.soft((cards[i].querySelector(".image") as HTMLElement).style.height).toBe(`${LARGE}px`);
        });
        // A row is the row's drawing, a card the large one (the library draws two).
        expect(ROW).toBeLessThan(40);
        expect(LARGE).toBeGreaterThanOrEqual(40);
    });

    it("the list has all three: a rim with a robot, a rim with a picture, and a picture with no rim", () => {
        const p = people();
        const kind = (account: string) => {
            const image = p.at("cards").querySelector(`[data-account="${account}"] .image`)!;
            const has = shapes(image);
            const picture = has.filter((shape) => shape.startsWith("image "));
            const robot = image.querySelectorAll("svg > g").length;
            const rim = !!personCoin(account).svg.match(/^<svg[^>]*>(<[a-z]+ [^>]*>)/) && has.length > 1 && !has[0].startsWith("image ");
            return `${rim ? "rim" : "no rim"}, ${picture.length ? "picture" : robot ? "robot" : "nothing"}`;
        };
        expect(kind("bob22")).toBe("rim, robot");
        expect(kind("carol3")).toBe("rim, picture");
        expect(kind("gracelin")).toBe("no rim, picture");
        const kinds = new Set(PEOPLE.map((one) => kind(one.account)));
        expect([...kinds].sort()).toEqual(["no rim, picture", "rim, picture", "rim, robot"]);
        // With no rim the picture is all there is.
        expect(shapes(p.at("cards").querySelector('[data-account="gracelin"] .image')!)).toEqual([`image ${PICTURES.grace}`]);
    });

    it("the copy shows the same name and the same picture as the one it copies, and another rim", () => {
        const [first, copy] = PEOPLE;
        expect(first.account).not.toBe(copy.account);
        const p = people();
        for (const list of ["rows", "cards"]) {
            const [one, other] = [first, copy].map((who) => p.at(list).querySelector(`[data-account="${who.account}"]`)!);
            expect.soft(one.querySelector(".shown")!.textContent).toBe("Maya Okafor");
            expect.soft(other.querySelector(".shown")!.textContent).toBe(one.querySelector(".shown")!.textContent);
            const pictures = [one, other].map((row) => row.querySelector("image")!.getAttribute("href"));
            expect.soft(pictures[0]).toBe(PICTURES.maya);
            expect.soft(pictures[1]).toBe(pictures[0]);
            // What is drawn round the picture is not the same: neither its shapes nor their colours.
            const rims = [one, other].map((row) =>
                [...row.querySelectorAll("svg > *")]
                    .filter((shape) => shape.tagName.toLowerCase() !== "image")
                    .map((shape) => shape.outerHTML)
                    .join(""),
            );
            expect.soft(rims[0]).not.toBe("");
            expect.soft(rims[1]).not.toBe(rims[0]);
        }
        // And by the recipe: another metal and another outline, which a row shows.
        const [mine, theirs] = [first, copy].map((who) => personCoin(who.account).recipe.rim);
        expect(theirs.metal).not.toBe(mine.metal);
        expect(theirs.blank).not.toBe(mine.blank);
    });

    it("the account's name stands under the name shown only where they are two", () => {
        const p = people();
        const card = (account: string) => p.at("cards").querySelector(`[data-account="${account}"]`)!;
        expect([card("carol3").querySelector(".shown")!.textContent, card("carol3").querySelector(".handle")?.textContent]).toEqual(["Carol Reyes", "carol3"]);
        expect([card("bob22").querySelector(".shown")!.textContent, card("bob22").querySelector(".handle")]).toEqual(["bob22", null]);
    });

    it("a list that could not be read is said as that", () => {
        const hooks = makeImageDummy({ prices: PRICES, people: PEOPLE }).hooks;
        const p = people({
            ...hooks,
            watchPeople: (onItem) => {
                onItem({ pending: false, followed: true, error: "no answer" });
                return () => {};
            },
        });
        expect(p.shown("people-unread")).toBe(true);
        expect(p.words("people-unread")).toBe("The list could not be read.");
        expect(p.at("rows").children.length).toBe(0);
        // Read: no such line.
        expect(people().shown("people-unread")).toBe(false);
    });
});

describe("your profile: what is paid for", () => {
    it("each control has the price of the moment beside it, in the token's coin and name", () => {
        const p = profile();
        expect([p.words("picture-price"), p.words("rim-price"), p.words("shown-as-price")]).toEqual(["103.6 PSI", "3,018.4 PSI", "8.1 PSI"]);
        for (const cell of ["picture-price", "rim-price", "shown-as-price"]) expect.soft(p.at(cell).querySelector("img.coin")?.getAttribute("src")).toBe(PSI.token.coin);
        // What the person has is on the page once.
        expect(p.shown("has")).toBe(true);
        expect(p.words("has")).toBe("You have 5,000 PSI");
        expect(p.root.textContent!.split("You have").length).toBe(2);
        // All three can be paid: all three are on, and nothing is red.
        expect([p.can("choose-picture"), p.can("no-rim"), p.can("shown-as")]).toEqual([true, true, true]);
        expect(p.root.querySelectorAll(".short").length).toBe(0);
    });

    it("the prices follow the hooks: when one moves, the page shows the new one", () => {
        const p = profile();
        p.dummy.setPrices({ ...PRICES, noRim: { ...PRICES.noRim, units: 29_990_000 } });
        expect([p.words("picture-price"), p.words("rim-price"), p.words("shown-as-price")]).toEqual(["103.6 PSI", "2,999 PSI", "8.1 PSI"]);
    });

    it("once a picture was paid for, another is half: the half beside the control, the whole struck out", () => {
        const p = profile({ mine: { account: ME, picture: PICTURE, paid: { picture: true, noRim: false } } });
        expect(p.at("picture-price").querySelector("s")?.textContent).toBe("103.6");
        expect(p.at("picture-price").querySelector(".amount")?.textContent).toBe("51.8 PSI");
        // (Nobody paid yet: the whole price, and nothing struck out.)
        expect(profile().at("picture-price").querySelector("s")).toBe(null);
        // The other two are as they were.
        expect([p.words("rim-price"), p.words("shown-as-price")]).toEqual(["3,018.4 PSI", "8.1 PSI"]);
    });

    it("the rim's removal, once paid for, says so and has no price: the rim goes on and off for nothing", async () => {
        const p = profile({ mine: { account: ME, rim: false, paid: { picture: false, noRim: true } }, has: 1 });
        expect(p.words("rim-price")).toBe("Paid");
        expect(p.at<HTMLInputElement>("no-rim").checked).toBe(true);
        expect(p.can("no-rim")).toBe(true);
        p.set("no-rim", false);
        expect(p.words("pay")).toBe("Save");
        p.press("pay");
        await settled();
        p.dummy.confirm();
        expect(p.dummy.confirmed().rim).toBe(true);
        expect(p.dummy.confirmed().has.units).toBe(10_000);
        // And off again: still nothing.
        p.set("no-rim", true);
        expect(p.words("pay")).toBe("Save");
        expect(p.can("pay")).toBe(true);
    });

    it("a control whose price is more than the person has is off, its price red, and what the person has is the reason", () => {
        const p = profile({ has: 60 });
        expect([p.can("choose-picture"), p.can("no-rim"), p.can("shown-as")]).toEqual([false, false, true]);
        expect(["picture-price", "rim-price", "shown-as-price"].map((cell) => p.at(cell).classList.contains("short"))).toEqual([true, true, false]);
        // The prices are still said.
        expect([p.words("picture-price"), p.words("rim-price")]).toEqual(["103.6 PSI", "3,018.4 PSI"]);
        // The reason is on the page once, and each control that is off points at it.
        expect(p.words("has")).toBe("You have 60 PSI");
        for (const control of ["choose-picture", "no-rim"]) {
            expect.soft(p.root.querySelector(`#${p.at(control).getAttribute("aria-describedby")}`)?.textContent).toBe("You have 60 PSI");
            expect.soft(p.at(control).title).toBe("You have 60 PSI");
        }
        expect(p.at("shown-as").getAttribute("aria-describedby")).toBe(null);
        // Nothing at all: the third is off as well.
        const none = profile({ has: 8 });
        expect([none.can("choose-picture"), none.can("no-rim"), none.can("shown-as")]).toEqual([false, false, false]);
        expect(none.at("shown-as-price").classList.contains("short")).toBe(true);
        // Exactly the price: it can be paid.
        const exact = profile({ has: 103.6 });
        expect([exact.can("choose-picture"), exact.at("picture-price").classList.contains("short")]).toEqual([true, false]);
    });

    it("what a control may cost is what is left after the rest of what was chosen", () => {
        const p = profile({ has: 3_100 });
        expect([p.can("choose-picture"), p.can("no-rim"), p.can("shown-as")]).toEqual([true, true, true]);
        p.set("no-rim", true);
        // 81.6 left: not a picture (103.6), but a name shown (8.1). The rim's own switch stays on, to be put back.
        expect([p.can("choose-picture"), p.can("no-rim"), p.can("shown-as")]).toEqual([false, true, true]);
        expect(p.at("picture-price").classList.contains("short")).toBe(true);
        expect(p.at("rim-price").classList.contains("short")).toBe(false);
        p.set("no-rim", false);
        expect(p.can("choose-picture")).toBe(true);
        expect(p.at("picture-price").classList.contains("short")).toBe(false);
    });

    it("a price that rises past what the person has, after they chose it: its price is red, nothing can be paid, and the choice can still be taken back", () => {
        const p = profile({ has: 3_100 });
        p.set("no-rim", true);
        expect(p.words("pay")).toBe("Pay 3,018.4 PSI");
        p.dummy.setPrices({ ...PRICES, noRim: { ...PRICES.noRim, units: 40_000_000 } });
        expect([p.words("rim-price"), p.at("rim-price").classList.contains("short")]).toEqual(["4,000 PSI", true]);
        expect(p.can("pay")).toBe(false);
        // The switch is on: the rim can be put back.
        expect(p.can("no-rim")).toBe(true);
        p.set("no-rim", false);
        // Put back, it cannot be taken off again: that would be refused.
        expect([p.at<HTMLInputElement>("no-rim").checked, p.can("no-rim")]).toEqual([false, false]);
    });

    it("prices that could not be read are said as that, with Refresh: no figure, nothing free, nothing to pay", () => {
        const p = profile({ pricesUnread: 2 });
        expect(p.shown("prices-unread")).toBe(true);
        expect(p.at("prices-unread").querySelector("span")!.textContent).toBe("Prices could not be read");
        expect([p.words("picture-price"), p.words("rim-price"), p.words("shown-as-price")]).toEqual(["", "", ""]);
        expect(p.shown("has")).toBe(false);
        // What the person chooses is still shown as others would see it, and cannot be paid.
        p.type("shown-as", "Alice Liddell");
        expect(p.words("preview-name")).toBe("Alice Liddell");
        expect(p.words("pay")).toBe("Pay");
        expect(p.can("pay")).toBe(false);
        expect(p.at("pay").getAttribute("aria-describedby")).toBe(p.at("prices-unread").id);
        // Refresh asks again; still not read: still said.
        p.press("refresh");
        expect(p.dummy.calls).toEqual(["refreshPrices"]);
        expect(p.shown("prices-unread")).toBe(true);
        expect(p.can("pay")).toBe(false);
        // Read: the prices, and the name can be paid.
        p.press("refresh");
        expect(p.shown("prices-unread")).toBe(false);
        expect([p.words("picture-price"), p.words("rim-price"), p.words("shown-as-price")]).toEqual(["103.6 PSI", "3,018.4 PSI", "8.1 PSI"]);
        expect(p.words("pay")).toBe("Pay 8.1 PSI");
        expect(p.can("pay")).toBe(true);
    });

    it("prices of nothing are said as Free, and a change is saved, not paid", async () => {
        const p = profile({ prices: null, has: 0 });
        expect([p.words("picture-price"), p.words("rim-price"), p.words("shown-as-price")]).toEqual(["Free", "Free", "Free"]);
        expect(p.shown("prices-unread")).toBe(false);
        expect(p.shown("has")).toBe(false);
        expect([p.can("choose-picture"), p.can("no-rim"), p.can("shown-as")]).toEqual([true, true, true]);
        p.set("no-rim", true);
        p.type("shown-as", "Alice Liddell");
        expect(p.words("pay")).toBe("Save");
        p.press("pay");
        await settled();
        p.dummy.confirm();
        expect([p.dummy.confirmed().rim, p.dummy.confirmed().displayName, p.dummy.confirmed().has.units]).toEqual([false, "Alice Liddell", 0]);
    });
});

describe("your profile: as others will see it, before anything is paid", () => {
    it("shows the person's image and name as they are: the robot in the rim, and the account's name once", () => {
        const p = profile();
        expect(p.at("preview-image").innerHTML).toBe(written(personCoin(ME, { size: OWN, robots: ROBOT_PARTS }).svg));
        expect([p.words("preview-name"), p.words("preview-account")]).toEqual([ME, ""]);
        expect(p.at<HTMLInputElement>("no-rim").checked).toBe(false);
        expect(p.at<HTMLInputElement>("shown-as").value).toBe("");
        expect(p.words("choose-picture")).toBe("Choose a picture");
        expect(p.shown("remove-picture")).toBe(false);
        // Nothing chosen: nothing to pay, and nothing to cancel.
        expect(p.can("pay")).toBe(false);
        expect(p.shown("cancel")).toBe(false);
    });

    it("what the person has is what the controls hold", () => {
        const p = profile({ mine: { account: ME, displayName: "Alice Liddell", picture: PICTURE, rim: false, paid: { picture: true, noRim: true } } });
        expect(p.at("preview-image").innerHTML).toBe(written(personCoin(ME, { size: OWN, picture: PICTURE, rim: false, robots: ROBOT_PARTS }).svg));
        expect([p.words("preview-name"), p.words("preview-account")]).toEqual(["Alice Liddell", ME]);
        expect(p.at<HTMLInputElement>("no-rim").checked).toBe(true);
        expect(p.at<HTMLInputElement>("shown-as").value).toBe("Alice Liddell");
        expect(p.words("choose-picture")).toBe("Change picture");
        expect(p.shown("remove-picture")).toBe(true);
    });

    it("a name typed, the rim taken off and a picture chosen show at once, and nothing is asked of anybody", async () => {
        const p = profile({ pick: async () => PICTURE });
        p.type("shown-as", "Alice Liddell");
        expect([p.words("preview-name"), p.words("preview-account")]).toEqual(["Alice Liddell", ME]);
        p.set("no-rim", true);
        expect(p.at("preview-image").innerHTML).toBe(written(personCoin(ME, { size: OWN, rim: false, robots: ROBOT_PARTS }).svg));
        p.set("no-rim", false);
        p.press("choose-picture");
        await settled();
        expect(p.at("preview-image").innerHTML).toBe(written(personCoin(ME, { size: OWN, picture: PICTURE, robots: ROBOT_PARTS }).svg));
        expect(p.words("choose-picture")).toBe("Change picture");
        // The picture is inside the rim: the rim's shapes are those of the image with no picture.
        const rimOf = (markup: string) => shapes(Object.assign(document.createElement("span"), { innerHTML: markup }))[0];
        expect(shapes(p.at("preview-image"))[0]).toBe(rimOf(personCoin(ME, { size: OWN }).svg));
        // Only the chooser was asked for; the network has what it had.
        expect(p.dummy.calls).toEqual(["choosePicture"]);
        expect(p.dummy.confirmed()).toMatchObject({ displayName: "", picture: "", rim: true });
        expect(p.dummy.confirmed().has.units).toBe(50_000_000);
        // The name typed is the person's: the page does not write over it.
        expect(p.at<HTMLInputElement>("shown-as").value).toBe("Alice Liddell");
    });

    it("no picture chosen changes nothing; a file that is no picture is said", async () => {
        const none = profile({ pick: async () => null });
        none.press("choose-picture");
        await settled();
        expect(none.at("preview-image").innerHTML).toBe(written(personCoin(ME, { size: OWN, robots: ROBOT_PARTS }).svg));
        expect(none.can("pay")).toBe(false);
        const bad = profile({ pick: () => Promise.reject(new Error("no picture")) });
        bad.press("choose-picture");
        await settled();
        expect(bad.words("status")).toBe("That file is not a picture.");
        expect(bad.can("pay")).toBe(false);
    });

    it("Pay says the sum of what was chosen; Cancel puts back what the person has", async () => {
        const p = profile({ pick: async () => PICTURE });
        p.type("shown-as", "Alice Liddell");
        expect(p.words("pay")).toBe("Pay 8.1 PSI");
        p.set("no-rim", true);
        expect(p.words("pay")).toBe("Pay 3,026.5 PSI");
        p.press("choose-picture");
        await settled();
        expect(p.words("pay")).toBe("Pay 3,130.1 PSI");
        expect(p.at("pay").querySelector("img.coin")?.getAttribute("src")).toBe(PSI.token.coin);
        expect(p.can("pay")).toBe(true);
        p.press("cancel");
        expect([p.words("preview-name"), p.at<HTMLInputElement>("shown-as").value, p.at<HTMLInputElement>("no-rim").checked]).toEqual([ME, "", false]);
        expect(p.at("preview-image").innerHTML).toBe(written(personCoin(ME, { size: OWN, robots: ROBOT_PARTS }).svg));
        expect(p.can("pay")).toBe(false);
        expect(p.dummy.calls).toEqual(["choosePicture"]);
    });

    it("the account's own name typed, or spaces, is no name shown: nothing to pay", () => {
        const p = profile();
        p.type("shown-as", `  ${ME} `);
        expect([p.words("preview-name"), p.words("preview-account")]).toEqual([ME, ""]);
        expect(p.can("pay")).toBe(false);
        p.type("shown-as", "   ");
        expect(p.words("preview-name")).toBe(ME);
        expect(p.can("pay")).toBe(false);
    });

    it("taking a picture away costs nothing, and the robot is back", async () => {
        const p = profile({ mine: { account: ME, picture: PICTURE, paid: { picture: true, noRim: false } } });
        p.press("remove-picture");
        expect(p.at("preview-image").innerHTML).toBe(written(personCoin(ME, { size: OWN, robots: ROBOT_PARTS }).svg));
        expect(p.words("pay")).toBe("Save");
        expect(p.shown("remove-picture")).toBe(false);
        p.press("pay");
        await settled();
        p.dummy.confirm();
        expect([p.dummy.confirmed().picture, p.dummy.confirmed().has.units]).toEqual(["", 50_000_000]);
    });
});

describe("your profile: paying", () => {
    it("Pay asks for what is shown, once; it shows as saving until the network has it, and the person has that much less", async () => {
        const p = profile({ pick: async () => PICTURE });
        p.type("shown-as", " Alice Liddell ");
        p.press("choose-picture");
        await settled();
        p.press("pay");
        expect(p.can("pay")).toBe(false);
        await settled();
        expect(p.dummy.calls.slice(1)).toEqual([`change ${JSON.stringify({ displayName: " Alice Liddell ", picture: `picture of ${PICTURE.length}`, rim: true })}`]);
        expect(p.shown("pending")).toBe(true);
        expect(p.words("has")).toBe("You have 4,888.3 PSI");
        p.dummy.confirm();
        expect(p.shown("pending")).toBe(false);
        expect(p.dummy.confirmed()).toMatchObject({ displayName: "Alice Liddell", picture: PICTURE, rim: true, paid: { picture: true, noRim: false } });
        // What was chosen is what the person has now: nothing more to pay, and the next picture is half.
        expect([p.words("preview-name"), p.at<HTMLInputElement>("shown-as").value]).toEqual(["Alice Liddell", "Alice Liddell"]);
        expect(p.can("pay")).toBe(false);
        expect(p.at("picture-price").querySelector(".amount")?.textContent).toBe("51.8 PSI");
    });

    it("another picture after the first is paid at half, and another name shown at the whole price again", async () => {
        const pictures = [OTHER];
        const p = profile({ mine: { account: ME, displayName: "Alice Liddell", picture: PICTURE, paid: { picture: true, noRim: false } }, pick: async () => pictures.shift() ?? null });
        p.press("choose-picture");
        await settled();
        expect(p.words("pay")).toBe("Pay 51.8 PSI");
        p.type("shown-as", "Alice L");
        expect(p.words("pay")).toBe("Pay 59.9 PSI");
        p.press("pay");
        await settled();
        p.dummy.confirm();
        expect(p.dummy.confirmed()).toMatchObject({ displayName: "Alice L", picture: OTHER });
        expect(figure(p.dummy.confirmed().has)).toBe("4,940.1");
    });

    it("a change that is refused is said, with the reason, and what was chosen stays to be changed", async () => {
        const p = profile({ has: 20 });
        p.type("shown-as", "Alice Liddell");
        // (The price rises under the person: the page had 8.1, the network wants more than they have.)
        const hooks = p.dummy.hooks;
        const change = hooks.change.bind(hooks);
        hooks.change = async (wanted) => {
            p.dummy.setPrices({ ...PRICES, displayName: { ...PRICES.displayName, units: 250_000 } });
            return change(wanted);
        };
        p.press("pay");
        await settled();
        expect(p.words("status")).toBe("Not changed: you have 20 PSI.");
        expect(p.dummy.confirmed().displayName).toBe("");
        expect(p.at<HTMLInputElement>("shown-as").value).toBe("Alice Liddell");
        // The new price is shown, red; the sum is more than the person has and cannot be paid.
        expect(p.words("shown-as-price")).toBe("25 PSI");
        expect(p.at("shown-as-price").classList.contains("short")).toBe(true);
        expect(p.words("pay")).toBe("Pay 25 PSI");
        expect(p.can("pay")).toBe(false);
        expect(p.at("pay").getAttribute("aria-describedby")).toBe(p.at("has").id);
    });

    it("the reckoning: a first picture whole, another half, none nothing; no rim once; each new name shown, the account's own nothing", () => {
        const mine = (has: Partial<ImageMine>): ImageMine => ({ account: ME, displayName: "", picture: "", rim: true, paid: { picture: false, noRim: false }, has: { units: 0, ...PSI }, ...has });
        const cost = (has: Partial<ImageMine>, wanted: { displayName?: string; picture?: string; rim?: boolean }) => {
            const now = mine(has);
            const { picture, noRim, displayName, total } = costOf(now, PRICES, { displayName: now.displayName, picture: now.picture, rim: now.rim, ...wanted });
            expect(total).toBe(picture + noRim + displayName);
            return [picture, noRim, displayName].map((units) => units / 10_000);
        };
        expect(cost({}, {})).toEqual([0, 0, 0]);
        expect(cost({}, { picture: PICTURE })).toEqual([103.6, 0, 0]);
        expect(cost({ picture: PICTURE, paid: { picture: true, noRim: false } }, { picture: OTHER })).toEqual([51.8, 0, 0]);
        expect(cost({ picture: PICTURE, paid: { picture: true, noRim: false } }, { picture: "" })).toEqual([0, 0, 0]);
        // (Once paid for, also after the picture was taken away.)
        expect(cost({ paid: { picture: true, noRim: false } }, { picture: PICTURE })).toEqual([51.8, 0, 0]);
        expect(cost({}, { rim: false })).toEqual([0, 3_018.4, 0]);
        expect(cost({ paid: { picture: false, noRim: true } }, { rim: false })).toEqual([0, 0, 0]);
        expect(cost({ rim: false, paid: { picture: false, noRim: true } }, { rim: true })).toEqual([0, 0, 0]);
        expect(cost({}, { displayName: "Alice" })).toEqual([0, 0, 8.1]);
        expect(cost({ displayName: "Alice" }, { displayName: "Alice L" })).toEqual([0, 0, 8.1]);
        expect(cost({ displayName: "Alice" }, { displayName: " Alice " })).toEqual([0, 0, 0]);
        expect(cost({ displayName: "Alice" }, { displayName: "" })).toEqual([0, 0, 0]);
        expect(cost({ displayName: "Alice" }, { displayName: ME })).toEqual([0, 0, 0]);
        expect(cost({}, { displayName: "Alice", picture: PICTURE, rim: false })).toEqual([103.6, 3_018.4, 8.1]);
    });

    it("an amount is written with commas between the thousands and no noughts at the end", () => {
        expect([0, 5, 81_000, 10_000_000, 30_183_750, 12_345_678_900].map((units) => figure({ units, precision: 4 }))).toEqual(["0", "0.0005", "8.1", "1,000", "3,018.375", "1,234,567.89"]);
        expect(figure({ units: 1_036, precision: 1 })).toBe("103.6");
        expect(figure({ units: 3_018, precision: 0 })).toBe("3,018");
    });
});

describe("the mock's states of a profile", () => {
    const state = (show: (typeof PROFILE_STATES)[number]) => profile(sampleFor(show, PRICES));
    const cells = (p: ReturnType<typeof profile>) => [p.words("picture-price"), p.words("rim-price"), p.words("shown-as-price")];

    it("are the six it lists, each drawn as what it is called", () => {
        expect(PROFILE_STATES.map((show) => SHOW[show])).toEqual(["Nothing bought", "Picture bought", "Everything bought", "Cannot pay", "Prices could not be read", "Prices are 0"]);

        const none = state("none");
        expect(cells(none)).toEqual(["103.6 PSI", "3,018.4 PSI", "8.1 PSI"]);
        expect(shapes(none.at("preview-image")).some((shape) => shape.startsWith("image "))).toBe(false);
        expect([none.can("choose-picture"), none.can("no-rim"), none.can("shown-as")]).toEqual([true, true, true]);

        const picture = state("picture");
        expect(cells(picture)).toEqual(["103.651.8 PSI", "3,018.4 PSI", "8.1 PSI"]);
        expect(shapes(picture.at("preview-image")).some((shape) => shape === `image ${PICTURES.alice}`)).toBe(true);
        expect(picture.words("preview-name")).toBe(ME);

        const all = state("all");
        expect(cells(all)).toEqual(["103.651.8 PSI", "Paid", "8.1 PSI"]);
        expect(shapes(all.at("preview-image"))).toEqual([`image ${PICTURES.alice}`]);
        expect([all.words("preview-name"), all.words("preview-account")]).toEqual(["Alice Liddell", ME]);

        const short = state("short");
        expect(short.words("has")).toBe("You have 60 PSI");
        expect([short.can("choose-picture"), short.can("no-rim"), short.can("shown-as")]).toEqual([false, false, true]);

        const unread = state("unread");
        expect(unread.shown("prices-unread")).toBe(true);
        expect(cells(unread)).toEqual(["", "", ""]);
        unread.press("refresh");
        expect(cells(unread)).toEqual(["103.6 PSI", "3,018.4 PSI", "8.1 PSI"]);

        expect(cells(state("free"))).toEqual(["Free", "Free", "Free"]);
    });

    it("what the person has in each is what is left of 5,000 after what the state says was bought", () => {
        const left = (bought: number) => figure({ units: 50_000_000 - bought, precision: 4 });
        expect(state("picture").words("has")).toBe(`You have ${left(PRICES.picture.units)} PSI`);
        expect(state("all").words("has")).toBe(`You have ${left(PRICES.picture.units + PRICES.noRim.units + PRICES.displayName.units)} PSI`);
    });
});

describe("a name being typed", () => {
    const pick = () => mounted((root) => mountPickName(root, ROBOT_PARTS));

    it("with nothing typed the place is empty: no account's rim and no robot", () => {
        const p = pick();
        expect(p.at("typed-image").innerHTML).toBe(written(emptyCoin(TYPED)));
        expect(p.at("typed-image").style.width).toBe(`${TYPED}px`);
        expect(p.at("typed-image").style.height).toBe(`${TYPED}px`);
    });

    it("at every keystroke the image is that of the account typed so far, from the name alone", () => {
        const p = pick();
        const seen = new Set<string>();
        for (const typed of ["m", "ma", "may", "maya", "maya7"]) {
            p.type("pick", typed);
            expect.soft(p.at("typed-image").innerHTML, typed).toBe(written(personCoin(typed, { size: TYPED, robots: ROBOT_PARTS }).svg));
            seen.add(p.at("typed-image").innerHTML);
        }
        expect(seen.size).toBe(5);
        p.type("pick", "");
        expect(p.at("typed-image").innerHTML).toBe(written(emptyCoin(TYPED)));
    });

    it("the field writes a name as a name is written, as it is typed, and the image is of what the field then holds", () => {
        const p = pick();
        p.type("pick", "Maya Okafor_7!");
        expect(p.at<HTMLInputElement>("pick").value).toBe("maya-okafor-7");
        expect(p.at("typed-image").innerHTML).toBe(written(personCoin("maya-okafor-7", { size: TYPED, robots: ROBOT_PARTS }).svg));
        expect([tidyName("ALICE7"), tidyName("a  b"), tidyName("é$x"), tidyName("ok-9")]).toEqual(["alice7", "a-b", "x", "ok-9"]);
    });

    it("the place being typed at stays where the person is typing", () => {
        const p = pick();
        const field = p.at<HTMLInputElement>("pick");
        field.value = "maXya";
        field.setSelectionRange(3, 3);
        field.dispatchEvent(new Event("input", { bubbles: true }));
        expect([field.value, field.selectionStart, field.selectionEnd]).toEqual(["maxya", 3, 3]);
        field.value = "ma!ya";
        field.setSelectionRange(3, 3);
        field.dispatchEvent(new Event("input", { bubbles: true }));
        expect([field.value, field.selectionStart]).toEqual(["maya", 2]);
    });

    it("the field is nobody's sign-in: an example for a placeholder, no saved names offered", () => {
        const field = pick().at<HTMLInputElement>("pick");
        expect([field.getAttribute("placeholder"), field.getAttribute("autocomplete"), field.getAttribute("autocapitalize"), field.getAttribute("data-1p-ignore"), field.hasAttribute("name"), field.type]).toEqual(["alice7", "off", "none", "true", false, "text"]);
        // And so is the name shown, in a profile.
        const shownAs = profile().at<HTMLInputElement>("shown-as");
        expect([shownAs.getAttribute("placeholder"), shownAs.getAttribute("autocomplete"), shownAs.getAttribute("data-lpignore"), shownAs.hasAttribute("name")]).toEqual(["Alice Liddell", "off", "true", false]);
    });

    it("after it is stopped nothing more is drawn", () => {
        const p = pick();
        p.type("pick", "maya");
        const drawn = p.at("typed-image").innerHTML;
        p.stop();
        p.type("pick", "maya7");
        expect(p.at("typed-image").innerHTML).toBe(drawn);
    });
});

describe("why every account has its own image", () => {
    it("is behind an i in each view, which says so to whoever asks it", () => {
        const views = [people(), profile(), mounted((root) => mountPickName(root, ROBOT_PARTS))];
        for (const view of views) expect.soft([view.at("why").getAttribute("aria-label"), view.at("why").title, view.words("why")]).toEqual([WHY, WHY, "i"]);
        expect(document.querySelector('[data-testid="why-dialog"]')).toBe(null);
    });

    it("opens three examples, each a drawing and one line; then, last, whose drawings the robots are made from and under which licence", () => {
        const p = people();
        p.press("why");
        const dialog = document.querySelector<HTMLDialogElement>('[data-testid="why-dialog"]')!;
        expect(dialog.open).toBe(true);
        expect(dialog.querySelector("h2")!.textContent).toBe(WHY);
        const cases = [...dialog.querySelectorAll(".cases > li")];
        expect(cases.length).toBe(3);
        for (const one of cases) {
            expect.soft(one.querySelectorAll(".image svg").length).toBeGreaterThan(0);
            expect.soft(one.querySelectorAll("p").length).toBe(1);
        }
        // The first: one picture and one name under two rims.
        const [one, other] = [...cases[0].querySelectorAll(".image")];
        expect(one.querySelector("image")!.getAttribute("href")).toBe(other.querySelector("image")!.getAttribute("href"));
        expect([...cases[0].querySelectorAll(".called")].map((called) => called.textContent)).toEqual(["Sam Lee", "Sam Lee"]);
        expect(shapes(one)[0]).not.toBe(shapes(other)[0]);
        // The second: a robot, then a picture, in the same rim. The third: a picture alone.
        const [robot, picture] = [...cases[1].querySelectorAll(".image")];
        expect([robot.querySelectorAll("svg > g").length, robot.querySelectorAll("image").length, picture.querySelectorAll("image").length]).toEqual([1, 0, 1]);
        expect(shapes(robot)[0]).toBe(shapes(picture)[0]);
        expect(shapes(cases[2].querySelector(".image")!).map((shape) => shape.split(" ")[0])).toEqual(["image"]);
        // Last of all, after the examples, and once.
        const credit = dialog.querySelector('[data-testid="credit"]')!;
        expect(dialog.lastElementChild).toBe(credit);
        expect(dialog.querySelectorAll(".credit").length).toBe(1);
        expect(cases[2].compareDocumentPosition(credit) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
        expect(credit.textContent).toBe(
            "The robots are based on the Classic robots by Zikri Kader from Robohash (robohash.org), used under the Creative Commons Attribution licence (CC BY 4.0), redrawn as vector art with changes and new parts of our own.",
        );
        expect([...credit.querySelectorAll("a")].map((link) => [link.getAttribute("href"), link.getAttribute("rel"), link.textContent])).toEqual([["https://creativecommons.org/licenses/by/4.0/", "noopener noreferrer", "Creative Commons Attribution licence (CC BY 4.0)"]]);
    });

    it("closes, and is gone from the page", () => {
        const p = profile();
        p.press("why");
        const dialog = document.querySelector<HTMLDialogElement>('[data-testid="why-dialog"]')!;
        dialog.querySelector<HTMLButtonElement>('[data-testid="why-close"]')!.click();
        expect(dialog.open).toBe(false);
        expect(document.querySelector('[data-testid="why-dialog"]')).toBe(null);
        // And opens again.
        p.press("why");
        expect(document.querySelectorAll('[data-testid="why-dialog"]').length).toBe(1);
    });
});
