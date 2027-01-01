// THE BOUND ON A PICTURE'S PATH, AND ON THE ADDRESS MADE OF IT.
//
// WHAT IT IS FOR. Where a picture is comes to a page as text: a path on the
// profiles service's site, as Profiles' client plugin answers it. The page
// writes that text into an address and asks for it as its own user. So the
// text is held here to what a picture's path is, and the address to the one
// that was written: text that is no path, or that a browser would resolve to
// another place than it was written under, has no address, and no picture is
// asked for. (Home's page holds the same bound for the dock's own picture,
// in its own-picture.ts.)
//
// NOTHING IS IMPORTED HERE, and nothing of a page is read: a page that
// reaches shared-ui by a relative path can call this file as it is.

/** The most characters of a picture's path. */
const MAX_PICTURE_PATH = 256;

/** Whether `text` holds a character under 0x20 (a control character). */
const holdsControl = (text: string): boolean => {
    for (let i = 0; i < text.length; ++i) if (text.charCodeAt(i) < 0x20) return true;
    return false;
};

/**
 * A PICTURE'S PATH AS AN ADDRESS WRITES IT, and `?v=<block>` after it where
 * `pictureBlock` (the block the picture was last seen to change in) is not
 * 0. Undefined: `picture` is no path.
 *
 * A PATH is at most 256 characters, begins with `/` and not with `//` (that
 * begins a host), and holds no backslash (a browser reads one as `/`) and no
 * control character.
 *
 * EACH PART IS WRITTEN PERCENT-ENCODED, the `/` between the parts kept. A
 * part that holds `#`, `?` or `%` would otherwise end or change the address:
 * an account whose name does not fit its number is written `#` and thirteen
 * characters, and its picture's path ends in that. Text with a part that
 * cannot be written so (one half of a character pair, alone) is no path.
 */
export const writtenPicturePath = (picture: string, pictureBlock?: number): string | undefined => {
    const isPath = picture.length <= MAX_PICTURE_PATH && picture.startsWith("/") && !picture.startsWith("//") && !picture.includes("\\") && !holdsControl(picture);
    if (!isPath) return undefined;
    try {
        return picture.split("/").map(encodeURIComponent).join("/") + (pictureBlock ? `?v=${pictureBlock}` : "");
    } catch {
        return undefined;
    }
};

/**
 * WHETHER A WHOLE ADDRESS (its origin, and the path under it) IS STILL THE
 * ADDRESS THAT WAS WRITTEN once a browser resolves it. A part `..` is
 * resolved away, and the address then names another place than it was
 * written under (another app's door): it is not the one that was written.
 * Nor is text that is no whole address.
 */
export const staysAsWritten = (address: string): boolean => {
    try {
        return new URL(address).href === address;
    } catch {
        return false;
    }
};
