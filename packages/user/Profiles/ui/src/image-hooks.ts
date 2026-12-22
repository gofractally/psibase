// THE CONTRACT between the page of a person's image (image-page.ts) and whatever answers it: how people are drawn
// (a rim from the account, a robot or a picture inside it: common-lib `person-coin.ts`), and the three things about
// one's own image that are paid for (gofractally/psibase#3075).
//
// NOTHING LIVE ANSWERS IT YET. No service charges for a picture, for the rim's removal or for a name shown, and no
// plugin says what they cost: the only hooks are the dummy's (image-hooks-dummy.ts), in the mock (image-mock.ts) and
// in the tests. It is kept apart from `ProfilesHooks` (hooks.ts) for that reason: the live page is as it was.
//
// As in hooks.ts, WHAT IS READ IS WATCHED: each watcher is handed an answer now and again whenever it changes. An
// answer with no `data` could not be read, which is not the same as nothing there, and never the same as free.
import type { Live } from "./hooks";

/** A token as it is shown: its name, and its coin (an address or a `data:` URL of a picture). */
export type Token = { name: string; coin: string };

/** An amount of a token: whole parts of its smallest (`units`), and how many digits it has after the point. */
export type Amount = { units: number; precision: number; token: Token };

/** What each paid thing costs at this moment. */
export type ImagePrices = {
    /** A first picture of one's own. */
    picture: Amount;
    /** Another picture, once one was paid for. */
    pictureChange: Amount;
    /** The rim taken off. */
    noRim: Amount;
    /** A name shown that is not the account's. */
    displayName: Amount;
};

/** The signed-in person's image, and what they have. */
export type ImageMine = {
    account: string;
    /** The name others see; "": the account's own. */
    displayName: string;
    /** The person's picture (an address or a `data:` URL); "": none, and the account's robot is drawn. */
    picture: string;
    /** Whether the rim is drawn. */
    rim: boolean;
    /** What was paid for once: a first picture (another is half), and the rim's removal (it is theirs to put on and take off). */
    paid: { picture: boolean; noRim: boolean };
    /** What the person can pay with. */
    has: Amount;
};

/** What a person wants shown of themself: asked for in one go. */
export type Wanted = { displayName: string; picture: string; rim: boolean };

/** Somebody, as a list of people shows them: who, their last words and when. */
export type Shown = { account: string; displayName: string; picture: string; rim: boolean; says: string; at: string };

export interface ImageHooks {
    /** The person's own image and what they have: now, and whenever it changes. Returns the stop. */
    watchMine(onItem: (item: Live<ImageMine>) => void): () => void;
    /** What the paid things cost: now, and whenever a price moves. Returns the stop. */
    watchPrices(onItem: (item: Live<ImagePrices>) => void): () => void;
    /** The people a list shows: now, and whenever one changes. Returns the stop. */
    watchPeople(onItem: (item: Live<Shown[]>) => void): () => void;
    /** The prices are asked for again, now: after an answer that could not be read. */
    refreshPrices(): void;
    /** The person chooses a picture on the device; nothing leaves it. Null: none chosen. Rejects where the file is no picture. */
    choosePicture(): Promise<string | null>;
    /** The person's image and name become `wanted`, and what that costs is paid. Rejects with the reason in words. */
    change(wanted: Wanted): Promise<void>;
}
