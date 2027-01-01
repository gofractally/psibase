// THE SIGNED-IN PERSON'S OWN PICTURE AND DISPLAY NAME, AS THE DOCK DRAWS THEM (main.ts `fillTop`: the bar's button;
// `mePanel`: the head of the account's panel).
//
// WHAT IS DRAWN. Where the person's profile names a picture, that picture stands in place of the letter, in the
// letter's own size and shape. The letter stays where the profile names no picture, where nothing is answered yet,
// where the profile could not be read, and where the picture does not load (its address is then not drawn again
// until the profile's answer names another). `@name` stays wherever it is drawn: the account's name is what says who
// is signed in. A display name is drawn in ONE place, the head of the open panel: as the bold line, with `@name` a
// line of its own under it. No ring is drawn around the picture: the dock drew a letter here, and draws one still.
//
// WHERE IT COMES FROM. Profiles' client plugin answers the dock as its own view, live (hooks.ts `profile`): asked
// for the account that is signed in and for no other, and not at all while nobody is signed in (`ownProfile`). The
// page fetches nothing for it and nothing runs on a clock: the plugin's next answer is the next drawing.
//
// WHAT A PLUGIN HANDS IS BOUNDED WHERE IT IS DRAWN: the picture's path (`picturePath`), the address made of it
// (`pictureAddress`), the display name's length (`shownName`). A name goes to the dock's `el` as text, never as
// markup.
//
// Built with the dock's own `el`, handed in: this file touches no page, and is tested without one.
import { PROFILE_APP, type Who, mayAskApps, throughHome } from "./asks";
import type { HomeHooks, Live, Profile, Watch } from "./hooks";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

/** The most characters of a picture's path that are made an address of. */
const MAX_PICTURE_PATH = 256;
/** The most characters of a display name that are drawn. (Profiles' plugin's schema names no length.) */
const MAX_SHOWN_NAME = 64;
/** The line under who is signed in, in the head of the account's panel. */
const SIGNED_IN = "Signed in, for every app here";

/**
 * THE WATCH OF THE SIGNED-IN ACCOUNT'S OWN PROFILE. None for a visitor, and none while who is signed in is not known
 * (asks.ts `mayAskApps`): nothing is asked then. The account handed to the hook is the one that is signed in; the
 * dock opens no other account's profile.
 */
export const ownProfile = (hooks: Pick<HomeHooks, "profile">, who: Who): Watch<Profile | null> | undefined => (mayAskApps(who) ? hooks.profile(who) : undefined);

/** Whether `text` holds a character under 0x20 (a control character). */
const holdsControl = (text: string) => {
    for (let i = 0; i < text.length; ++i) if (text.charCodeAt(i) < 0x20) return true;
    return false;
};

/**
 * THE BOUND ON A PICTURE'S PATH, as far as the door does not hold it already: it does not begin with two `/` (that
 * begins a host), holds no backslash (a browser reads one as `/`) and no control character, and is at most 256
 * characters. Anything else is no path, and no picture is drawn for it.
 * THAT IT BEGINS WITH `/` IS THE DOOR'S OWN RULE, kept in its one place: asks.ts `throughHome` has no address for
 * what does not (the plugin's "no picture", the empty text, among it).
 */
const picturePath = (said: string): string | undefined =>
    said.length <= MAX_PICTURE_PATH && !said.startsWith("//") && !said.includes("\\") && !holdsControl(said) ? said : undefined;

/**
 * THE ADDRESS A PICTURE IS ASKED AT: the dock's own door to Profiles (asks.ts `throughHome`: it has none for a
 * visitor), the path under it, and `?v=<block>` once the picture has been seen to change. (The path stays when the
 * picture changes: the block makes it another address to the browser, which then asks again.)
 *
 * EACH PART OF A PATH A PLUGIN HANDED IS WRITTEN PERCENT-ENCODED, the `/` between the parts kept. A part that holds
 * `#`, `?` or `%` would otherwise end or change the address: an account whose name does not fit its number is
 * written `#` and thirteen characters, and its picture's path ends in that.
 *
 * AND THE ADDRESS IS HELD TO THE DOOR IT WAS MADE FOR. Resolved as a browser resolves it from the dock's page
 * (`here`: the page's origin), it is the address that was written, at the dock's own origin: so it is under Profiles'
 * door. A path whose resolving would change it (a part `..`, which leaves the door for another app's) has no address.
 * Nor has a path that cannot be written as an address at all.
 */
const pictureAddress = (who: Who, here: string, picture: string, pictureBlock: number): string | undefined => {
    const path = picturePath(picture);
    if (path === undefined) return undefined;
    try {
        const address = throughHome(who, PROFILE_APP, `${path.split("/").map(encodeURIComponent).join("/")}${pictureBlock ? `?v=${pictureBlock}` : ""}`);
        return address !== undefined && new URL(address, here).href === `${new URL(here).origin}${address}` ? address : undefined;
    } catch {
        return undefined;
    }
};

/**
 * THE DISPLAY NAME AS IT IS DRAWN: what the account shows as its name, at most 64 characters of it. None where it has
 * given none (or only spaces), and none where the name it shows is its account's name itself: `@name` says that.
 */
const shownName = (who: string, displayName: string): string | undefined => {
    const name = Array.from(displayName.trim()).slice(0, MAX_SHOWN_NAME).join("");
    return name !== "" && name !== who ? name : undefined;
};

/**
 * WHAT THE DOCK HOLDS OF THE SIGNED-IN PERSON'S PROFILE, AND DRAWS OF IT. `heard` takes each thing the watch hands
 * (`ownProfile`) and says whether what is drawn changed: the dock then draws its bar and its open panel again.
 * `forget` when the account changes. `here`: the origin of the dock's page.
 */
export const ownPicture = (el: El, here: string) => {
    /** The profile answered last, and whose it is. None: nothing is answered (not yet, no profile, or it could not be read). */
    let held: { who: string; profile: Profile } | undefined;
    /** The picture's address that did not load. It is not drawn again until the answer names another picture or block. */
    let failed: string | undefined;
    /** The profile of `who` that is held: another account's is nobody's here. */
    const of = (who: string) => (held && held.who === who ? held.profile : undefined);
    const addressOf = (who: string) => {
        const profile = of(who);
        const address = profile ? pictureAddress(who, here, profile.picture, profile.pictureBlock) : undefined;
        return address !== failed ? address : undefined;
    };
    return {
        /**
         * What the watch of `who`'s profile handed. A profile is held; anything else (the account has made none, it
         * could not be read, what was handed holds no longer) is nothing answered. True where what is drawn changed.
         */
        heard(who: string, now: Live<Profile | null>): boolean {
            const before = held;
            const next = now.data ? { who, profile: now.data } : undefined;
            held = next;
            const [was, is] = [before?.profile, next?.profile];
            const moved = before?.who !== next?.who || was?.picture !== is?.picture || was?.pictureBlock !== is?.pictureBlock;
            // (Another picture, or another block of it: an address that did not load before is the past's.)
            if (moved) failed = undefined;
            return moved || was?.displayName !== is?.displayName;
        },
        /** Another account, or nobody: nothing of the one before is held. */
        forget() {
            held = undefined;
        },
        /**
         * THE PERSON'S MARK: their picture, in the letter's class (its size and shape), where their profile names one
         * that has an address; else the letter (`letter`: the dock's own mark for the account). A picture that does
         * not come is not left as a broken box: the letter stands in, there and at every drawing after.
         */
        mark(who: string, cls: string, letter: () => Node): Node {
            const address = addressOf(who);
            if (address === undefined) return letter();
            const image = el("img", { class: `${cls} icon`, alt: "", "aria-hidden": "true" });
            image.addEventListener(
                "error",
                () => {
                    failed = address;
                    image.replaceWith(letter());
                },
                { once: true },
            );
            image.src = address;
            return image;
        },
        /**
         * THE HEAD OF THE ACCOUNT'S PANEL (`me-who`): the person's mark, who is signed in, and the line under it.
         * `name`: the account's name as the dock says it (`@name`). With a display name that is drawn (`shownName`)
         * the bold line is that name and `@name` is a line of its own under it; with none, `@name` is the bold line,
         * as it was.
         */
        head(who: string, mark: Node, name: Node): Node {
            const profile = of(who);
            const shown = profile ? shownName(who, profile.displayName) : undefined;
            return el("div", { class: "item", id: "me-who" }, mark, el("div", {}, ...(shown === undefined ? [el("b", {}, name)] : [el("b", {}, shown), el("div", {}, name)]), el("small", {}, SIGNED_IN)));
        },
    };
};
