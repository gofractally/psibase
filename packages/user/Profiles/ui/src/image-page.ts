// THE PAGE OF A PERSON'S IMAGE (gofractally/psibase#3075): how people are drawn, and what a person may change
// about how they are. A MOCK ONLY for now (image-mock.html, image-mock.ts): nothing live has it.
//
// A PERSON IS DRAWN BY ONE FUNCTION, the library's `personCoin`: a rim worked out from the account's name (the ring
// of every coin the account issues), and inside it the account's robot or, where the person has one, their
// picture. The drawing is worked out HERE, where the person is shown, each time: nothing generated is kept or
// asked of anybody.
//
// Three views, each drawn from what its hooks hand it (image-hooks.ts):
//
//   mountPeople     the people of a list, as a list's rows and large;
//   mountProfile    the person's own image, and the three things about it that are paid for, each an ordinary
//                   control with its price of the moment beside it. What the person chooses is shown at once, as
//                   others will see it; nothing is paid before "Pay";
//   mountPickName   a name being typed, and beside it the image that account would have (the library's
//                   `namePreview`), drawn again at every keystroke.
//
// A CONTROL THAT WOULD BE REFUSED IS OFF: one whose price is more than what the person has left after the rest of
// what they chose. Its price is red, and what the person has is on the page once, above the prices.
//
// PRICES THAT COULD NOT BE READ are said as that, with "Refresh", and nothing can be paid: never drawn as free.
// A price of nothing is said as "Free".
import { namePreview } from "../../../CommonApi/common/packages/common-lib/src/name-preview";
import { personCoin } from "../../../CommonApi/common/packages/common-lib/src/person-coin";
import { quietField } from "../../../CommonApi/common/packages/common-lib/src/quiet-field";
import type { RobotParts } from "../../../CommonApi/common/packages/common-lib/src/robot-parts";

import { why } from "./hooks";
import { costOf, differs, figure, nameShown, pricesNow } from "./image-cost";
import type { Amount, ImageHooks, ImageMine, ImagePrices, Shown, Wanted } from "./image-hooks";

type Child = Node | string | null | undefined | false;
const el = <K extends keyof HTMLElementTagNameMap>(tag: K, has: Record<string, string | boolean> = {}, ...children: Child[]) => {
    const made = document.createElement(tag);
    for (const [name, value] of Object.entries(has)) if (value !== false) made.setAttribute(name, value === true ? "" : value);
    made.append(...children.filter((child): child is Node | string => child !== null && child !== undefined && child !== false));
    return made;
};

/** The side of a person's image in a list's row, large, in one's own profile and beside a name being typed. */
export const ROW = 36;
export const LARGE = 96;
export const OWN = 128;
export const TYPED = 64;

/** The place of an image: of its own size before anything is drawn in it, so that nothing moves. */
const placeOf = (size: number, has: Record<string, string> = {}) => {
    const place = el("span", { class: "image", ...has });
    place.style.width = place.style.height = `${size}px`;
    return place;
};

/** A person's image: worked out here, from the account, each time it is shown. */
export const imageOf = (who: { account: string; picture: string; rim: boolean }, size: number, robots?: RobotParts): HTMLElement => {
    const place = placeOf(size);
    place.innerHTML = personCoin(who.account, { size, picture: who.picture || undefined, rim: who.rim, robots }).svg;
    return place;
};

/** An amount as it is shown: the token's coin, the figure, the token's name. */
export const amountOf = (amount: Amount): HTMLElement =>
    el("span", { class: "amount" }, !!amount.token.coin && el("img", { class: "coin", alt: "", src: amount.token.coin, width: "18", height: "18" }), `${figure(amount)} ${amount.token.name}`);

// ---------------------------------------------------------------- why every account has an image

export const WHY = "Why does every account have its own image?";

/** A picture for the examples: hills under a sun. */
const EXAMPLE = `data:image/svg+xml,${encodeURIComponent(
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><rect width="96" height="96" fill="#ffd9a0"/><circle cx="66" cy="34" r="14" fill="#ff8a3d"/><path d="M0 96V62l26-20 22 18 20-12 28 22v26z" fill="#3f7d5a"/><path d="M0 96V76l30-14 32 16 34-10v28z" fill="#2c5a40"/></svg>',
)}`;

/** The examples, each a drawing and one line; and, last and small, whose drawings the robots are made from. */
const whyDialog = (robots?: RobotParts) => {
    const close = el("button", { type: "button", class: "close", "aria-label": "Close", "data-testid": "why-close" }, "×");
    const called = (who: HTMLElement, words: string) => el("span", { class: "called" }, who, el("span", {}, words));
    const shown = (...children: Child[]) => el("span", { class: "drawing" }, ...children);
    const dialog = el(
        "dialog",
        { class: "why-dialog", "aria-labelledby": "why-title", "data-testid": "why-dialog" },
        el("header", {}, el("h2", { id: "why-title" }, WHY), close),
        el(
            "ul",
            { class: "cases" },
            el(
                "li",
                {},
                shown(called(imageOf({ account: "samlee", picture: EXAMPLE, rim: true }, 56, robots), "Sam Lee"), called(imageOf({ account: "sam-lee2", picture: EXAMPLE, rim: true }, 56, robots), "Sam Lee")),
                el("p", {}, "Anyone can copy your picture and the name you show. A copy has a rim of its own."),
            ),
            el(
                "li",
                {},
                shown(imageOf({ account: "samlee", picture: "", rim: true }, 56, robots), el("span", { class: "then", "aria-hidden": "true" }, "→"), imageOf({ account: "samlee", picture: EXAMPLE, rim: true }, 56, robots)),
                el("p", {}, "A robot is free. A picture of your own is paid for, and so is every copy of it."),
            ),
            el("li", {}, shown(imageOf({ account: "samlee", picture: EXAMPLE, rim: false }, 56, robots)), el("p", {}, "An image with no rim costs the most to have, and to copy.")),
        ),
        el(
            "p",
            { class: "credit", "data-testid": "credit" },
            "The robots are based on the Classic robots by Zikri Kader from Robohash (robohash.org), used under the ",
            el("a", { href: "https://creativecommons.org/licenses/by/4.0/", target: "_blank", rel: "noopener noreferrer" }, "Creative Commons Attribution licence (CC BY 4.0)"),
            ", redrawn as vector art with changes and new parts of our own.",
        ),
    );
    close.addEventListener("click", () => dialog.close());
    dialog.addEventListener("close", () => dialog.remove());
    return dialog;
};

/** The "i" that opens the examples. */
export const whyButton = (robots?: RobotParts): HTMLElement => {
    const button = el("button", { type: "button", class: "why", "aria-label": WHY, title: WHY, "data-testid": "why" }, el("span", { "aria-hidden": "true" }, "i"));
    button.addEventListener("click", () => {
        const dialog = whyDialog(robots);
        button.ownerDocument.body.append(dialog);
        dialog.showModal();
    });
    return button;
};

// ---------------------------------------------------------------- the people of a list

export const mountPeople = (root: HTMLElement, hooks: ImageHooks, robots?: RobotParts): (() => void) => {
    const rows = el("ul", { class: "rows", "data-testid": "rows" });
    const cards = el("ul", { class: "cards", "data-testid": "cards" });
    const unread = el("p", { class: "unread", role: "status", "data-testid": "people-unread", hidden: true }, "The list could not be read.");
    root.replaceChildren(
        el("section", { class: "panel", "aria-labelledby": "chats-title" }, el("header", {}, el("h2", { id: "chats-title" }, "Chats"), whyButton(robots)), unread, rows),
        el("section", { class: "panel", "aria-labelledby": "people-title" }, el("header", {}, el("h2", { id: "people-title" }, "People")), cards),
    );
    return hooks.watchPeople((item) => {
        unread.hidden = !!item.data;
        const people: Shown[] = item.data ?? [];
        rows.replaceChildren(
            ...people.map((one) =>
                el(
                    "li",
                    { class: "person-row", "data-account": one.account },
                    imageOf(one, ROW, robots),
                    el("span", { class: "who" }, el("span", { class: "shown" }, nameShown(one.account, one.displayName)), el("span", { class: "says" }, one.says)),
                    el("span", { class: "at" }, one.at),
                ),
            ),
        );
        cards.replaceChildren(
            ...people.map((one) => {
                const shown = nameShown(one.account, one.displayName);
                // (The account's name under the name shown, where they are two.)
                return el("li", { class: "person-card", "data-account": one.account }, imageOf(one, LARGE, robots), el("span", { class: "shown" }, shown), shown !== one.account && el("span", { class: "handle" }, one.account));
            }),
        );
    });
};

// ---------------------------------------------------------------- one's own image

export const mountProfile = (root: HTMLElement, hooks: ImageHooks, robots?: RobotParts): (() => void) => {
    let mine: ImageMine | undefined;
    let mineUnread = false;
    let pending = false;
    let prices: ImagePrices | undefined;
    /** What the person chose here and has not paid for: each only once they touched it. */
    let draft: Partial<Wanted> = {};
    /** A change was asked for and has not been answered. */
    let busy = false;

    const image = placeOf(OWN, { "data-testid": "preview-image" });
    const shownName = el("span", { class: "shown", "data-testid": "preview-name" });
    const saving = el("span", { class: "chip", "data-testid": "pending", hidden: true }, "Saving…");
    const handle = el("div", { class: "handle", "data-testid": "preview-account" });
    const notRead = el("p", { class: "unread", role: "status", "data-testid": "mine-unread", hidden: true }, "Your profile could not be read.");

    const has = el("div", { class: "has", id: "you-have", "data-testid": "has" });
    const choose = el("button", { type: "button", "data-testid": "choose-picture" });
    const remove = el("button", { type: "button", "data-testid": "remove-picture" }, "Remove");
    const picturePrice = el("span", { class: "price", "data-testid": "picture-price" });
    const noRim = el("input", { type: "checkbox", role: "switch", id: "no-rim", "data-testid": "no-rim" });
    const rimPrice = el("span", { class: "price", "data-testid": "rim-price" });
    const shownAs = quietField(el("input", { enterkeyhint: "done", maxlength: "40", "data-testid": "shown-as" }), { example: "Alice Liddell", id: "shown-as" });
    const namePrice = el("span", { class: "price", "data-testid": "shown-as-price" });

    const refresh = el("button", { type: "button", "data-testid": "refresh" }, "Refresh");
    const unread = el("div", { class: "unread", id: "prices-unread", role: "status", "data-testid": "prices-unread", hidden: true }, el("span", {}, "Prices could not be read"), refresh);
    const status = el("span", { class: "status bad", role: "status", "data-testid": "status" });
    const cancel = el("button", { type: "button", "data-testid": "cancel", hidden: true }, "Cancel");
    const pay = el("button", { type: "button", class: "primary", "data-testid": "pay" });
    const form = el(
        "div",
        { class: "paid", "data-testid": "paid" },
        has,
        el("div", { class: "line", "data-testid": "picture-line" }, el("span", { class: "what" }, "Picture"), el("span", { class: "control" }, choose, remove), picturePrice),
        el("div", { class: "line", "data-testid": "rim-line" }, el("label", { class: "what", for: "no-rim" }, "No rim"), el("span", { class: "control" }, el("label", { class: "switch" }, noRim)), rimPrice),
        el("div", { class: "line", "data-testid": "shown-as-line" }, el("label", { class: "what", for: "shown-as" }, "Shown as"), el("span", { class: "control" }, shownAs), namePrice),
        unread,
        el("div", { class: "actions" }, status, cancel, pay),
    );

    root.replaceChildren(
        el(
            "section",
            { class: "panel profile", "aria-labelledby": "profile-title" },
            el("header", {}, el("h2", { id: "profile-title" }, "Your profile"), whyButton(robots)),
            notRead,
            el("div", { class: "card" }, image, el("div", { class: "names" }, el("div", {}, shownName, saving), handle)),
            form,
        ),
    );

    const wanted = (now: ImageMine): Wanted => ({ displayName: draft.displayName ?? now.displayName, picture: draft.picture ?? now.picture, rim: draft.rim ?? now.rim });

    /** A price beside its control: the amount, "Free", or nothing where no price is known. Red where it cannot be paid. */
    const priced = (cell: HTMLElement, amount: Amount | undefined, short: boolean, was?: Amount) => {
        cell.classList.toggle("short", short);
        if (!amount) cell.replaceChildren();
        else if (amount.units === 0) cell.replaceChildren("Free");
        else if (was) cell.replaceChildren(el("s", { class: "was" }, figure(was)), amountOf(amount));
        else cell.replaceChildren(amountOf(amount));
    };
    /** A control that is off says why to whoever asks it: what the person has. */
    const off = (control: HTMLButtonElement | HTMLInputElement, is: boolean, because: string) => {
        control.disabled = is;
        if (is && because) {
            control.setAttribute("aria-describedby", "you-have");
            control.title = because;
        } else {
            control.removeAttribute("aria-describedby");
            control.removeAttribute("title");
        }
    };

    const draw = () => {
        notRead.hidden = !mineUnread;
        form.hidden = !mine;
        if (!mine) return;
        const want = wanted(mine);
        const shown = nameShown(mine.account, want.displayName);

        // As others will see it, before anything is paid.
        image.innerHTML = personCoin(mine.account, { size: OWN, picture: want.picture || undefined, rim: want.rim, robots }).svg;
        shownName.textContent = shown;
        handle.textContent = shown !== mine.account ? mine.account : "";
        saving.hidden = !pending;

        const cost = prices && costOf(mine, prices, want);
        const now = prices && pricesNow(mine, prices);
        const costs = !!prices && Object.values(prices).some((price) => price.units > 0);
        const youHave = `You have ${figure(mine.has)} ${mine.has.token.name}`;
        has.hidden = !costs;
        has.replaceChildren("You have ", amountOf(mine.has));

        // What is left for a control, once the rest of what was chosen is paid: its price is more than that, and it is off.
        const left = (own: number) => mine!.has.units - (cost ? cost.total - own : 0);
        const pictureShort = !!now && !!cost && now.picture.units > left(cost.picture);
        const rimShort = !!now?.noRim && !!cost && now.noRim.units > left(cost.noRim);
        const nameShort = !!now && !!cost && now.displayName.units > left(cost.displayName);

        choose.textContent = want.picture ? "Change picture" : "Choose a picture";
        off(choose, busy || pictureShort, pictureShort ? youHave : "");
        remove.hidden = !want.picture;
        remove.disabled = busy;
        priced(picturePrice, now?.picture, pictureShort, now?.half && now.picture.units > 0 ? now.full : undefined);

        noRim.checked = !want.rim;
        // (A rim already off can be put back on whatever the person has.)
        off(noRim, busy || (rimShort && want.rim), rimShort && want.rim ? youHave : "");
        if (now && !now.noRim) rimPrice.replaceChildren(el("span", { class: "owned" }, "Paid"));
        else priced(rimPrice, now?.noRim ?? undefined, rimShort);
        if (now && !now.noRim) rimPrice.classList.remove("short");

        if (draft.displayName === undefined && shownAs.value !== mine.displayName) shownAs.value = mine.displayName;
        // (A name shown already can be taken away whatever the person has.)
        const nameOff = nameShort && !want.displayName && !mine.displayName;
        off(shownAs, busy || nameOff, nameOff ? youHave : "");
        priced(namePrice, now?.displayName, nameShort);

        unread.hidden = !!prices;
        const changed = differs(mine, want);
        const tooMuch = !!cost && cost.total > mine.has.units;
        cancel.hidden = !changed;
        cancel.disabled = busy;
        pay.classList.toggle("short", tooMuch);
        if (cost && cost.total > 0) pay.replaceChildren("Pay ", amountOf({ ...mine.has, units: cost.total }));
        else pay.replaceChildren(cost ? "Save" : "Pay");
        pay.disabled = busy || !changed || !cost || tooMuch;
        if (!cost) pay.setAttribute("aria-describedby", "prices-unread");
        else if (tooMuch) pay.setAttribute("aria-describedby", "you-have");
        else pay.removeAttribute("aria-describedby");
    };

    const say = (words: string) => {
        status.textContent = words;
    };
    choose.addEventListener("click", () => {
        say("");
        hooks.choosePicture().then(
            (picture) => {
                if (picture === null) return;
                draft.picture = picture;
                draw();
            },
            () => say("That file is not a picture."),
        );
    });
    remove.addEventListener("click", () => {
        say("");
        draft.picture = "";
        draw();
    });
    noRim.addEventListener("change", () => {
        say("");
        draft.rim = !noRim.checked;
        draw();
    });
    shownAs.addEventListener("input", () => {
        say("");
        draft.displayName = shownAs.value;
        draw();
    });
    cancel.addEventListener("click", () => {
        say("");
        draft = {};
        draw();
    });
    refresh.addEventListener("click", () => hooks.refreshPrices());
    pay.addEventListener("click", () => {
        if (!mine) return;
        say("");
        busy = true;
        draw();
        hooks
            .change(wanted(mine))
            .then(
                () => {
                    draft = {};
                },
                (failed) => say(`Not changed: ${why(failed)}.`),
            )
            .finally(() => {
                busy = false;
                draw();
            });
    });

    const stops = [
        hooks.watchMine((item) => {
            mineUnread = !item.data;
            if (item.data) mine = item.data;
            pending = item.pending;
            draw();
        }),
        hooks.watchPrices((item) => {
            prices = item.data;
            draw();
        }),
    ];
    return () => stops.forEach((stop) => stop());
};

// ---------------------------------------------------------------- a name being typed

/** What is typed, as a name is written: small letters, a hyphen for a space, nothing else kept. The person is never asked to. */
export const tidyName = (typed: string): string =>
    typed
        .toLowerCase()
        .replace(/[\s_]+/g, "-")
        .replace(/[^a-z0-9-]/g, "");

export const mountPickName = (root: HTMLElement, robots?: RobotParts): (() => void) => {
    const place = placeOf(TYPED, { "data-testid": "typed-image" });
    const field = quietField(el("input", { enterkeyhint: "done", "data-testid": "pick" }), { example: "alice7", id: "pick", label: "What you want to be called" });
    // The field writes the name as a name is written, as it is typed; the place the person was typing at stays theirs.
    field.addEventListener("input", () => {
        const tidy = tidyName(field.value);
        if (tidy === field.value) return;
        const at = tidyName(field.value.slice(0, field.selectionStart ?? field.value.length)).length;
        field.value = tidy;
        field.setSelectionRange(at, at);
    });
    // (After the line above: the image is of the name as the field now holds it.)
    const preview = namePreview(field, place, { size: TYPED, robots });
    root.replaceChildren(el("section", { class: "panel pick", "aria-labelledby": "pick-title" }, el("header", {}, el("h2", { id: "pick-title" }, "Pick a name"), whyButton(robots)), el("div", { class: "pick-line" }, place, field)));
    return preview.stop;
};
