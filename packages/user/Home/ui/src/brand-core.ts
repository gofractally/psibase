// THE NETWORK'S OWN NAME AND LOGO, as its profile document says them (brand.ts fetches; Branding's PROFILE.md is the
// format). What is decided without a browser: which bytes a content id names, what the document says, and which
// image a logo's bytes are. README, decision 42.
//
// THE PROVEN NAME of a network is an account name, lower case (`branding`'s `networkName`); the name AS PEOPLE READ
// IT ("Psinet") is the profile document's `name`, and its logo the image the document names by content id (`icon`).
// Both are fetched from the network's Files and CHECKED AGAINST THEIR IDS before they are shown.

/** The most bytes a profile document and a logo have (Branding `MAX_PROFILE`, `MAX_LOGO`). */
export const MAX_PROFILE = 16 * 1024;
export const MAX_LOGO = 32 * 1024;

const BASE32 = "abcdefghijklmnopqrstuvwxyz234567";
/**
 * The SHA-256 a content id of ONE RAW CHUNK names: the text form is `b`, then the base32 (lower case, no padding) of
 * `01 55 12 20` and the 32 bytes. Undefined: it is not such an id (a file of several chunks, or not an id at all).
 */
export const digestOf = (id: string): Uint8Array | undefined => {
    if (!/^b[a-z2-7]{58}$/.test(id)) return undefined;
    const bytes: number[] = [];
    let bits = 0;
    let held = 0;
    for (const letter of id.slice(1)) {
        held = ((held << 5) | BASE32.indexOf(letter)) & 0x1fff;
        bits += 5;
        if (bits >= 8) {
            bits -= 8;
            bytes.push((held >> bits) & 0xff);
        }
    }
    if (bytes.length !== 36 || bytes[0] !== 0x01 || bytes[1] !== 0x55 || bytes[2] !== 0x12 || bytes[3] !== 0x20) return undefined;
    return Uint8Array.from(bytes.slice(4));
};
/** Whether `hash` (the SHA-256 of some bytes) is the one `id` names. */
export const names = (id: string, hash: Uint8Array): boolean => {
    const digest = digestOf(id);
    return !!digest && digest.length === hash.length && digest.every((byte, i) => byte === hash[i]);
};

/** The address of what an id names, through the dock's own host. */
export const byId = (id: string) => `/proxy/ipfs/ipfs/${id}`;

/** The longest name shown. */
export const MAX_NAME = 45;
/** What the dock reads of a profile document (its plain values, pjson.ts): the name as displayed, and the logo's id. */
export const readProfile = (document: unknown): { name?: string; icon?: string } => {
    const said = document as { name?: unknown; icon?: unknown } | null;
    if (!said || typeof said !== "object") return {};
    const name = typeof said.name === "string" ? said.name.replace(/\p{Cc}/gu, " ").trim().slice(0, MAX_NAME) : "";
    const icon = typeof said.icon === "string" && digestOf(said.icon) ? said.icon : "";
    return { ...(name ? { name } : {}), ...(icon ? { icon } : {}) };
};

/** Which image these bytes begin as (the three a network's logo may be), or undefined. */
export const imageType = (bytes: Uint8Array): "image/png" | "image/jpeg" | "image/webp" | undefined => {
    const at = (i: number) => bytes[i];
    if (at(0) === 0x89 && at(1) === 0x50 && at(2) === 0x4e && at(3) === 0x47) return "image/png";
    if (at(0) === 0xff && at(1) === 0xd8 && at(2) === 0xff) return "image/jpeg";
    if (at(0) === 0x52 && at(1) === 0x49 && at(2) === 0x46 && at(3) === 0x46 && at(8) === 0x57 && at(9) === 0x45 && at(10) === 0x42 && at(11) === 0x50) return "image/webp";
    return undefined;
};

/** What is kept on the device of the network's branding (it is the network's, nobody's account's): for the first picture of the next load. */
export const BRAND_KEY = "home.brand";
export interface Brand {
    /** The profile document's id this was read from. */
    profile: string;
    name?: string;
    /** The logo, as a `data:` address (checked against its id when it was fetched). */
    logo?: string;
}
export const keptBrand = (kept: string | null): Brand | undefined => {
    try {
        const brand = JSON.parse(kept ?? "null") as Partial<Brand> | null;
        if (!brand || typeof brand.profile !== "string" || !digestOf(brand.profile)) return undefined;
        const name = typeof brand.name === "string" && brand.name.length <= MAX_NAME ? brand.name : undefined;
        const logo = typeof brand.logo === "string" && /^data:image\/(png|jpeg|webp);base64,[A-Za-z0-9+/=]+$/.test(brand.logo) && brand.logo.length < MAX_LOGO * 2 ? brand.logo : undefined;
        return { profile: brand.profile, ...(name ? { name } : {}), ...(logo ? { logo } : {}) };
    } catch {
        return undefined;
    }
};

/**
 * What `branding` said of the network's profile: `{ id }` (the document's id, or null: the network has none), or
 * undefined: NOTHING IS CONCLUDED, and what the dock showed stays. That is so for any status but 200 (401 where the
 * node lets nobody through without a session and nobody is signed in; an error), for a service without the field
 * (it says so in `errors`), and for an answer of another form. The dock asks once as it loads and not again.
 */
export const saidProfile = (status: number, answer: unknown): { id: string | null } | undefined => {
    if (status !== 200 || !answer || typeof answer !== "object") return undefined;
    const data = (answer as { data?: unknown }).data;
    if (!data || typeof data !== "object" || !("networkProfile" in data)) return undefined;
    const id = (data as { networkProfile?: unknown }).networkProfile;
    return { id: typeof id === "string" ? id : null };
};

/**
 * THE NAME THE BAR SHOWS FOR THE NETWORK, NEVER EMPTY: the name its profile says; else its proven name (`branding`'s
 * `networkName`); else the host this page is at; and where even that is nothing, the plain words. (Its picture, where
 * the profile gave none, is the letter mark of that name: main.ts `drawTop`. Never a picture that may not come.)
 */
export const PLAIN_NETWORK = "this network";
export const networkLabelOf = (profileName: string | undefined, provenName: string | undefined, host: string): string => profileName?.trim() || provenName?.trim() || host.trim() || PLAIN_NETWORK;
