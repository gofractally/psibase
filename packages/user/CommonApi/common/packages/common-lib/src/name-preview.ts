// THE IMAGE OF A NAME AS IT IS TYPED: beside a field in which a person picks an account's name, the image that
// account would have (person-coin.ts), drawn again at every keystroke from the typed name alone. Nothing is asked
// of anybody: the image is worked out on the device.
//
// One piece for every page that has such a field (a new account, an invitation's new name):
//
//   const preview = namePreview(field, place, { robots: robotParts() });
//   …
//   preview.stop();
//
// `place` is an element of the page's own with a fixed size (`size` pixels square, 64 where none is given): the
// image always has that size, so nothing moves as the person types. WITH NOTHING TYPED the place is drawn empty
// (`emptyCoin`): no account's rim, and no robot. The rim is drawn at once; the robot when the parts have arrived
// (`robots` may be the promise of them).
//
// THE NAME THE IMAGE IS OF is what is typed, as the account's name would be written: small letters, nothing round
// it (`nameOf`, for a page whose names follow another rule). The field itself is the page's: this piece reads it
// and never writes to it.
import { emptyCoin, personCoin } from "./person-coin.ts";
import type { RobotParts } from "./robot-parts.ts";

/** A text as the account's name it would be: small letters, no space round it. */
export const typedName = (typed: string): string => typed.trim().toLowerCase();

/** The image of `name` (markup): the account's image, or the empty place where there is no name. */
export const namePreviewOf = (name: string, options: { size?: number; robots?: RobotParts } = {}): string => (name ? personCoin(name, { size: options.size ?? 64, robots: options.robots }).svg : emptyCoin(options.size ?? 64));

export type NamePreviewOptions = {
    /** The side of the image, in pixels (64 where none is given). */
    size?: number;
    /** The robots' parts, or the promise of them (`robotParts()`). None: the rim alone is drawn. */
    robots?: RobotParts | Promise<RobotParts>;
    /** What is typed, as the name it would be (`typedName` where none is given). */
    nameOf?: (typed: string) => string;
};

/** What `namePreview` needs of a field and of the place the image is drawn in. */
export type PreviewField = { value: string; addEventListener(type: "input", listener: () => void): void; removeEventListener(type: "input", listener: () => void): void };
export type PreviewPlace = { innerHTML: string };

/**
 * The image of the name in `field`, kept drawn in `place` as the person types. `draw()` draws it now (after the
 * page changed the field itself); `stop()` ends it.
 */
export const namePreview = (field: PreviewField, place: PreviewPlace, options: NamePreviewOptions = {}) => {
    const nameOf = options.nameOf ?? typedName;
    let robots: RobotParts | undefined;
    let stopped = false;
    /** What is drawn: the name, and whether with the robot. Nothing is drawn twice. */
    let drawn: string | undefined;
    const draw = () => {
        if (stopped) return;
        const name = nameOf(field.value);
        const now = `${robots ? "robot" : "rim"} ${name}`;
        if (now === drawn) return;
        drawn = now;
        place.innerHTML = namePreviewOf(name, { size: options.size, robots });
    };
    field.addEventListener("input", draw);
    if (options.robots && typeof (options.robots as Promise<RobotParts>).then === "function") {
        (options.robots as Promise<RobotParts>).then(
            (parts) => {
                robots = parts;
                draw();
            },
            // (The parts could not be fetched: the rim stays, which is the account's own.)
            () => {},
        );
    } else robots = options.robots as RobotParts | undefined;
    draw();
    return {
        draw,
        stop: () => {
            stopped = true;
            field.removeEventListener("input", draw);
        },
    };
};
