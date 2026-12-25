// THE MOCK'S SAMPLE DATA for the image page (image-mock.ts): made-up people, made-up pictures, and what the person
// has in each state the mock shows. Nothing here is anybody's: the pictures are drawn in this file.
//
// AMONG THE PEOPLE IS A COPY: two accounts that show the same name and the same picture. What tells them apart in a
// list is the rim, which is worked out from each account's own name.
import type { ImageDummyOptions } from "./image-hooks-dummy";
import type { ImagePrices, Shown } from "./image-hooks";

const drawn = (body: string) => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96">${body}</svg>`)}`;

/** A made-up portrait: a head and shoulders in flat colours. */
const portrait = (back: string, skin: string, hair: string, top: string, long: boolean) =>
    drawn(
        `<rect width="96" height="96" fill="${back}"/>` +
            (long ? `<path d="M23 44c0-20 11-29 25-29s25 9 25 29v34H23z" fill="${hair}"/>` : "") +
            `<path d="M8 96c0-19 17-28 40-28s40 9 40 28z" fill="${top}"/>` +
            `<rect x="41" y="54" width="14" height="18" rx="6" fill="${skin}"/>` +
            `<circle cx="48" cy="42" r="19" fill="${skin}"/>` +
            `<path d="M28 41c0-14 9-23 20-23s20 9 20 23c-5-8-12-12-20-12s-15 4-20 12z" fill="${hair}"/>`,
    );

export const PICTURES = {
    maya: portrait("#f6c9a8", "#8d5a3b", "#2b1b12", "#d94f70", true),
    carol: portrait("#bfe3d0", "#e8b995", "#7a3e1d", "#2f6f8f", false),
    grace: portrait("#d6ccf2", "#f0c9a6", "#1d1d24", "#f2b33d", true),
    alice: portrait("#a9d4f5", "#f3cfb0", "#c98a2b", "#3b5bdb", true),
    bank: drawn('<rect width="96" height="96" fill="#0b3d5c"/><path d="M22 72V24h11l30 31V24h11v48H63L33 41v31z" fill="#ffffff"/><rect x="22" y="78" width="52" height="5" fill="#f2b33d"/>'),
} as const;

/** The person the mock is. */
export const ME = "alice7";

/** The people of the mock's list. The first two are the copy: one name shown, one picture, two accounts. */
export const PEOPLE: Shown[] = [
    { account: "mayaokafor", displayName: "Maya Okafor", picture: PICTURES.maya, rim: true, says: "Lunch on Thursday?", at: "09:41" },
    { account: "maya-okafor4", displayName: "Maya Okafor", picture: PICTURES.maya, rim: true, says: "New phone. Can you lend me 200 PSI till Friday?", at: "09:38" },
    { account: "bob22", displayName: "", picture: "", rim: true, says: "Got it, thanks", at: "09:12" },
    { account: "carol3", displayName: "Carol Reyes", picture: PICTURES.carol, rim: true, says: "Running ten minutes late", at: "08:57" },
    { account: "dave4", displayName: "", picture: "", rim: true, says: "Who is bringing the cake?", at: "08:30" },
    { account: "northwind", displayName: "Northwind Bank", picture: PICTURES.bank, rim: false, says: "Your statement is ready", at: "Mon" },
    { account: "erin88", displayName: "", picture: "", rim: true, says: "See you there", at: "Mon" },
    { account: "frank5", displayName: "Frank", picture: "", rim: true, says: "Call me when you can", at: "Sun" },
    { account: "gracelin", displayName: "Grace Lin", picture: PICTURES.grace, rim: false, says: "The photos are in the folder", at: "Sun" },
    { account: "heidi9", displayName: "", picture: "", rim: true, says: "Good night", at: "Sat" },
];

/** What the mock can show: the three views, and the states of one's own profile. */
export const SHOW = {
    people: "Who is who",
    name: "Pick a name",
    none: "Nothing bought",
    picture: "Picture bought",
    all: "Everything bought",
    short: "Cannot pay",
    unread: "Prices could not be read",
    free: "Prices are 0",
} as const;
export type Show = keyof typeof SHOW;

/** The states of one's own profile, in the order the mock lists them. */
export const PROFILE_STATES: Show[] = ["none", "picture", "all", "short", "unread", "free"];

/** What the dummy hooks are made with for `show`, at `prices`. */
export const sampleFor = (show: Show, prices: ImagePrices): Pick<ImageDummyOptions, "mine" | "has" | "prices" | "pricesUnread" | "people"> => {
    const mine: ImageDummyOptions["mine"] =
        show === "picture"
            ? { account: ME, picture: PICTURES.alice, paid: { picture: true, noRim: false } }
            : show === "all"
              ? { account: ME, displayName: "Alice Liddell", picture: PICTURES.alice, rim: false, paid: { picture: true, noRim: true } }
              : { account: ME };
    return {
        mine,
        has: show === "short" ? 60 : show === "picture" ? 4_896.4 : show === "all" ? 1_869.9 : 5_000,
        prices: show === "free" ? null : prices,
        pricesUnread: show === "unread" ? 1 : 0,
        people: PEOPLE,
    };
};
