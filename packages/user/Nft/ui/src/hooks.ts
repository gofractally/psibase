// THE ONE CONTRACT between the Nifty page and whatever answers it.
//
// Everything the page shows and does goes through an `NftHooks` and through nothing else. There are two:
// `hooks-live.ts` (the nft service's client plugin) and `hooks-dummy.ts` (sample data in memory: the unit tests).
// The page never asks which.
//
// WHAT IS READ IS WATCHED, NOT ASKED FOR. `watchMine` hands the page an answer now and again whenever it changes;
// the page draws what it is handed. What the person does (`mint`, `give`, ...) returns nothing to draw: the change
// shows because the watched answer changed, first marked `pending` (the network has not confirmed it yet), then not.
// The page never reads again after doing something.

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

/** An NFT the account owns. `offeredTo`: the account it is on offer to; "": it is not on offer. */
export type Held = { id: number; issuer: string; offeredTo: string };
/** An NFT on offer to the account. `from`: its owner, who offers it. */
export type Offered = { id: number; issuer: string; from: string };
/** What the signed-in account has. */
export type Mine = {
    account: string;
    owned: Held[];
    incoming: Offered[];
    /** The issuers whose NFTs become the account's as soon as they are sent. */
    autoAccept: string[];
    /** A list was cut (each at 1000). */
    more: boolean;
};

export interface NftHooks {
    session(): Session;
    /** Now, and at each change. Returns the stop. */
    onSession(handler: (session: Session) => void): () => void;

    /** What the account has: now, and whenever it changes. Returns the stop. */
    watchMine(onItem: (item: Live<Mine>) => void): () => void;
    /** What is watched is asked for again, now: after an answer that could not be read. */
    retry(): void;

    // What the person does. Each rejects with the plugin's own words for why not.
    /** A new NFT, the account's. */
    mint(): Promise<void>;
    /** The NFT `id` is sent to the account `to` (as typed), with a memo of at most 80 bytes. */
    give(id: number, to: string, memo: string): Promise<void>;
    /** The NFT `id`, on offer to the account, is accepted. */
    take(id: number, memo: string): Promise<void>;
    /** The account's offer of the NFT `id` is taken back. */
    takeBack(id: number, memo: string): Promise<void>;
    /** The NFT `id` is destroyed. */
    burn(id: number): Promise<void>;
    /** Whether the NFTs of `issuer` (as typed) become the account's as soon as they are sent. */
    setAutoAccept(issuer: string, on: boolean): Promise<void>;
}

/** What a failed hook says, for a person: the plugin's words, as it worded them. */
export const why = (e: unknown): string => (e as Error)?.message || String(e);
