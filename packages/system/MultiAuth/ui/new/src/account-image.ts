// AN ACCOUNT'S IMAGE on these pages, and THE GUIDE IT OPENS.
//
// AN ACCOUNT'S FACE (`face`) is the image every page draws for that account (the library's `personCoin`: its rim, and
// inside it its robot), wherever these pages show an account or a person: a row of the list, an owner of the form,
// an invitation, a card of "How it works". It stands where a round letter stood and is of that size, so nothing
// moves. It is worked out on the device from the account's name alone; the robot is drawn where the build hands over
// the robots' parts (`Drawn`), and where it hands over the promise of them the rim is drawn at once and the robot
// when they are here, IN PLACE (`partsOf`, `redrawFaces`): nothing else is drawn anew and nothing moves. Parts that
// could not be fetched leave the rim, and nothing is said.
//
// THE GUIDE: why every account has an image of its own, by example, and,
// last and small, THE CREDIT FOR THE ROBOTS' DRAWINGS. The words, what each example shows and the credit are THE
// LIBRARY'S (common-lib `image-guide.ts`, beside the robots' parts): this file draws them and writes none of its
// own. The images of the examples are the library's too (`personCoin`), drawn here from the account alone.
//
// `opensImageGuide(opener, host, robots)` makes a button the way to the guide: the guide's title is the button's
// tip, and what it is called to somebody who hears the page; choosing it (a press, or Enter or Space on it: it is
// a button) opens the guide over the page. The guide is a dialog of the browser's own: Escape closes it, and so
// does its "×", and the person is then where they were. Closed, it is gone from the page. One at a time.
import { type GuideImage, GUIDE_PICTURE, IMAGE_GUIDE, ROBOT_CREDIT } from "../../../../../user/CommonApi/common/packages/common-lib/src/image-guide";
import { personCoin } from "../../../../../user/CommonApi/common/packages/common-lib/src/person-coin";
import type { RobotParts } from "../../../../../user/CommonApi/common/packages/common-lib/src/robot-parts";

import { el } from "./page";

/** What the build hands a view to draw accounts' images with: the robots' parts, or the promise of them. None: an image is its rim alone. */
export type Drawn = { robots?: RobotParts | Promise<RobotParts> };

/** The side of a face in pixels: in a row (the list's, an owner's, a card's), and small beside a handle among several. */
export const FACE = { row: 44, small: 22 } as const;

/**
 * THE FACE OF `account`: its image as the library draws it at that size, in the place of the round letter (and with
 * its classes, so it stands where that stood). Not said to somebody who hears the page: the handle is beside it.
 */
export const face = (account: string, size: keyof typeof FACE = "row", robots?: RobotParts): HTMLElement => {
    const place = el("span", { class: `avatar${size === "row" ? " large" : ""} image`, "aria-hidden": "true", "data-image-of": account, "data-image-size": String(FACE[size]) });
    place.innerHTML = personCoin(account, { size: FACE[size], robots }).svg;
    return place;
};

/** Every face under `root`, drawn anew with `robots` in its own place: nothing else is touched. */
export const redrawFaces = (root: ParentNode, robots: RobotParts): void => {
    for (const place of root.querySelectorAll<HTMLElement>("[data-image-of]")) place.innerHTML = personCoin(place.dataset.imageOf ?? "", { size: Number(place.dataset.imageSize), robots }).svg;
};

/**
 * The robots' parts as `drawn` has them NOW (none: not handed over, or only promised). Where they are promised,
 * `arrived` is told once they are here; where they could not be fetched it is never told, and nothing is said.
 */
export const partsOf = (drawn: Drawn, arrived: (parts: RobotParts) => void): RobotParts | undefined => {
    const robots = drawn.robots;
    if (!robots) return undefined;
    if (typeof (robots as Promise<RobotParts>).then !== "function") return robots as RobotParts;
    (robots as Promise<RobotParts>).then(arrived, () => {});
    return undefined;
};

/** The guide's own id, its title's, its credit's, and the side of an example's image in pixels. */
export const IMAGE_GUIDE_AT = { id: "image-guide", title: "image-guide-title", credit: "image-credit", close: "image-guide-close", size: 56 } as const;

/** An example's image, as the library draws that account: with the robots' parts where they are handed over, else its rim alone. */
const shown = (image: GuideImage, robots?: RobotParts): HTMLElement => {
    const place = el("span", { class: "guide-image", "aria-hidden": "true" });
    place.innerHTML = personCoin(image.account, { size: IMAGE_GUIDE_AT.size, picture: image.picture ? GUIDE_PICTURE : undefined, rim: image.rim, robots }).svg;
    return image.called ? el("span", { class: "called" }, place, el("span", {}, image.called)) : place;
};

/** The guide: its title, each example (what it shows, and its one line), the credit with the licence's name as a link, and its "×". */
export const imageGuide = (robots?: RobotParts): HTMLDialogElement => {
    const close = el("button", { class: "close", id: IMAGE_GUIDE_AT.close, type: "button", "aria-label": "Close" }, "×");
    const dialog = el(
        "dialog",
        { class: "image-guide", id: IMAGE_GUIDE_AT.id, "aria-labelledby": IMAGE_GUIDE_AT.title },
        el("div", { class: "guide-head" }, el("h2", { id: IMAGE_GUIDE_AT.title }, IMAGE_GUIDE.title), close),
        el(
            "ul",
            { class: "guide-shows" },
            ...IMAGE_GUIDE.examples.map((one) =>
                el(
                    "li",
                    { "data-shows": one.id },
                    el("span", { class: "drawing" }, ...one.images.flatMap((image, place) => [place > 0 && one.becomes ? el("span", { class: "then", "aria-hidden": "true" }, "→") : null, shown(image, robots)])),
                    el("p", {}, one.line),
                ),
            ),
        ),
        el("p", { class: "credit", id: IMAGE_GUIDE_AT.credit }, ROBOT_CREDIT.before, el("a", { href: ROBOT_CREDIT.licence.href, target: "_blank", rel: "noopener noreferrer" }, ROBOT_CREDIT.licence.words), ROBOT_CREDIT.after),
    );
    close.addEventListener("click", () => dialog.close());
    // (Closed by its "×" or by Escape: it is gone, and the next one is drawn anew.)
    dialog.addEventListener("close", () => dialog.remove());
    return dialog;
};

/**
 * `opener` becomes the way to the guide, which is drawn in `host` when it is opened, with the robots' parts as
 * `robots` answers them then. Returns the stop: the button opens nothing any more, and a guide that is open is gone.
 */
export const opensImageGuide = (opener: HTMLButtonElement, host: HTMLElement, robots: () => RobotParts | undefined = () => undefined): (() => void) => {
    opener.title = IMAGE_GUIDE.title;
    opener.setAttribute("aria-label", IMAGE_GUIDE.title);
    opener.setAttribute("aria-haspopup", "dialog");
    let open: HTMLDialogElement | undefined;
    const press = () => {
        if (open?.isConnected) return;
        open = imageGuide(robots());
        host.append(open);
        open.showModal();
    };
    opener.addEventListener("click", press);
    return () => {
        opener.removeEventListener("click", press);
        open?.remove();
        open = undefined;
    };
};
