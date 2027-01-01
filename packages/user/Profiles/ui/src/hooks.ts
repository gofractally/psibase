// THE ONE CONTRACT between the Profile page and whatever answers it.
//
// Everything the page shows and does goes through a `ProfilesHooks` and through nothing else. There are two:
// `hooks-live.ts` (the profiles service's client plugin) and `hooks-dummy.ts` (sample data in memory: the mock and the
// unit tests). Which one a build has is the build's choice (`#hooks`); the page never asks. The terminal view keeps
// the same contract in Rust (cli-view/src/model.rs).
//
// WHAT IS READ IS WATCHED, NOT ASKED FOR. `watchMine` and `watchDecisions` hand the page an answer now and again
// whenever it changes; the page draws what it is handed. What the person does (`save`, `setPicture`, ...) returns
// nothing to draw: the change shows because the watched answer changed, first marked `pending` (the network has not
// confirmed it yet), then not. The page never reads again after doing something.

/** Who the page is for. */
export type Session = {
    /** False until it is known who is signed in. */
    ready: boolean;
    /** The signed-in account; "": nobody. */
    user: string;
    /** Something the person should know about what is shown (it may be behind); "": nothing. */
    notice: string;
};

/** One answer of something watched. */
export type Live<T> = {
    /** It includes what the person did and the network has not confirmed yet. */
    pending: boolean;
    /**
     * Changes made elsewhere arrive by themselves. False: what is shown is as of when it was opened or of the
     * person's last change here.
     */
    followed: boolean;
    /** What is watched; undefined: it could not be read (`error` says why, in words). */
    data?: T;
    error?: string;
};

/** A picture as its bytes. */
export type PictureBytes = { contentType: string; image: Uint8Array };

/** The signed-in person's own profile. */
export type Mine = {
    account: string;
    displayName: string;
    bio: string;
    /** Where the picture is; "": none. */
    picture: string;
    /** Changes when the picture does (the address stays the same). */
    pictureBlock: number;
    /** The picture just chosen, until the network has it: shown from its bytes. */
    unsavedPicture: PictureBytes | null;
    /** Where others reach this account; "": none said. */
    provider: string;
};

/** An app the person allowed, or said no to. `since`: seconds. */
export type Granted = { app: string; since: number };
/** An app that asks, and waits. `askedAt`: seconds. */
export type Asking = { id: string; app: string; origin: string; account: string; why: string; askedAt: number };
export type Decisions = { permissions: Granted[]; declined: Granted[]; requests: Asking[] };

export interface ProfilesHooks {
    session(): Session;
    /** Now, and at each change. Returns the stop. */
    onSession(handler: (session: Session) => void): () => void;

    /** The person's own profile: now, and whenever it changes. Returns the stop. */
    watchMine(onItem: (item: Live<Mine>) => void): () => void;
    /** The apps allowed, refused and asking: now, and whenever that changes. Returns the stop. */
    watchDecisions(onItem: (item: Live<Decisions>) => void): () => void;

    /** What is watched is asked for again, now: after an answer that could not be read. Each watcher is answered anew. */
    retry(): void;

    /** One press of Save: the words where they changed, the provider where it changed. Rejects with the reason in words. */
    save(change: { words: { displayName: string; bio: string } | null; provider: string | null }): Promise<void>;
    /** The person chooses a picture; it is made small and square on the device, and nothing is sent. Null: none chosen. */
    choosePicture(): Promise<PictureBytes | null>;
    setPicture(picture: PictureBytes): Promise<void>;
    removePicture(): Promise<void>;

    grant(app: string): Promise<void>;
    revoke(app: string): Promise<void>;
    askAgain(app: string): Promise<void>;
    answerRequest(id: string, allow: boolean): Promise<void>;

    /** Another app's request is to be shown now (its id). Returns the stop. */
    onPresent(handler: (request: string) => void): () => void;

    /** The address a picture is shown from. Undefined: `picture` is no path of a picture, and none is shown. */
    pictureSrc(picture: string, pictureBlock: number): string | undefined;
    /** This node's address: what an account that names no provider is offered. */
    thisNode(): string;
    links: { home(): string };
}

/** What a failed hook says, for a person. */
export const why = (e: unknown): string => (e as Error)?.message || String(e);
