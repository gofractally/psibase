// THE ONE CONTRACT between the "New shared account" page and whatever
// answers it.
//
// Everything the page shows and does goes through a `SharedHooks` and
// through nothing else. There are two: `hooks-live.ts` (auth-multi's client
// plugin, packages/system/MultiAuth/client-plugin) and `hooks-dummy.ts`
// (sample data in memory: the mock and the unit tests). Which one a build
// has is the build's choice (`#hooks`); the page never asks.
//
// WHAT IS READ IS WATCHED, NOT ASKED FOR (as packages/user/Profiles/ui does).
// A `watch…` hands the page an answer now and again whenever it changes; the
// page draws what it is handed. What the person does (`create`, an answer to
// an invitation) returns nothing to draw: the change shows because the watched answer
// changed, first marked `pending`, then not. The page never reads again
// after doing something.
//
// TO JOIN A SHARED ACCOUNT A PERSON ACCEPTS IT. Whoever makes one is in it
// at once and alone; everybody else they name is INVITED (`Group.invited`)
// and is in it only once they accept (`invites`). One who is invited is not
// among its people, does not count toward its "N of M", and does not have
// it among their shared accounts.
//
// WHAT THE HOOKS CANNOT SAY IS NOT ON THE PAGE: without `making` the page
// has no form; without `watchShared` it lists no shared account.

import type { NameRule } from "../../../../../user/CommonApi/common/packages/common-lib/src/typed-name";

/** Who the page is for. */
export type Session = {
    /** False until it is known who is signed in. */
    ready: boolean;
    /** The signed-in account; "": nobody. */
    user: string;
};

/** One answer of something watched. */
export type Live<T> = {
    /** It includes what the person did and the network has not confirmed yet. */
    pending: boolean;
    /** Changes made elsewhere arrive by themselves. False: it is as of when it was opened. */
    followed: boolean;
    /** What is watched; undefined: it could not be read (`error` says why, in words). */
    data?: T;
    error?: string;
};

/**
 * The facts of the rule a new account's name follows, as the client plugin answers them. The library's own (common-lib
 * `typed-name.ts`), whose one cleaner keeps what is typed to them.
 */
export type { NameRule };

/**
 * A shared account to make: its name, the people who approve (whoever makes it first: they are in it at once, the
 * others are invited), and how many of them must once they have accepted.
 */
export type Draft = { name: string; people: string[]; needed: number };

/**
 * A token as a person knows it: its name and its coin (a picture's address; a `data:` address where the coin is a
 * generated one). NEVER A HANDLE OR A NUMBER: what a token is called and which coin it has is not a page's to work
 * out, and the hooks hand it on as it is to be shown.
 */
export type Token = { name: string; coin: string };

/** An amount of a token: a whole number of its smallest part, of which `precision` digits stand after the point. */
export type Amount = { units: number; precision: number; token: Token };

/**
 * WHAT A NAME COSTS, as whatever prices names says it. A page shows `total` and nothing else of it. The parts are
 * there where they are said: the price of the name's length, what the name's own letters add to that, and the
 * length's band as the rule numbers them.
 */
export type NameQuote = { total: Amount; base?: Amount; letters?: Amount; band?: number };

/**
 * Something that waits in a shared account, for approval or (approved) to be sent: A NOTICE OF IT, and no more.
 * What it would send is not here: the account's own page shows that, as its service describes it, and takes the
 * approval and the send (`review`).
 */
export type Waiting = {
    id: number;
    proposer: string;
    /** The proposer's own words; "": none. THEIRS, never the page's: drawn set apart, as said by them. */
    reason: string;
    approvals: number;
    needed: number;
    /** The person can still approve it. */
    yours: boolean;
    /** It has the approvals it needs: it waits to be sent. */
    ready: boolean;
    /** The person may send it: it is ready, and they are one who may propose or approve. */
    sendable: boolean;
};

/** A shared account the person is in. */
export type Group = {
    account: string;
    /**
     * What the account is underneath, where that is said: the light form of an account with one owner, or a shared
     * account. NO PAGE DRAWS IT, AND NOTHING DRAWN DEPENDS ON IT: an account one person runs reads the same
     * whichever it is.
     */
    kind?: "one-owner" | "shared";
    /** It is being made: the network has not confirmed it yet. */
    pending: boolean;
    /** Who approves, by account: those who are in it. Empty: its people are not shown to the person. */
    people: string[];
    /** Who was invited and has not accepted: in it only once they do. */
    invited: string[];
    /** N of M, of those who are in it. */
    needed: number;
    approvers: number;
    waiting: Waiting[];
};

/** A shared account the person is invited to, and is not in. */
export type Invite = {
    account: string;
    /** Who invited them. */
    by: string;
    /** Who is in it. */
    people: string[];
    /** N of M, of those who are in it. */
    needed: number;
    approvers: number;
    /** The person's answer is on its way: "": none. */
    pending: "" | "accepting" | "declining";
};

export type SharedHooks = {
    session(): Session;
    /** The session now and at each change. Returns the stop. */
    onSession(handler: (session: Session) => void): () => void;
    signIn(): void;

    /**
     * WHAT THE NETWORK HAS OF ACCOUNTS' IMAGES. `paid`: a picture of one's own, and an image with no rim, can be
     * paid for there. ABSENT where nothing says it: a page then says nothing of either (only a plain yes is a yes).
     */
    images?: { paid: boolean };

    /** MAKING A SHARED ACCOUNT. ABSENT where one cannot be made: the page then has no form. */
    making?: {
        /** The rule of a new shared account's name: now, and whenever it changes. Returns the stop. */
        watchRule(onItem: (item: Live<NameRule>) => void): () => void;
        /**
         * WHAT `name` COSTS TO MAKE: asked anew at each key, and answered for that name (at once where the answer
         * is held, a moment later where it is asked for). Returns the stop: the answer for a name that is no
         * longer the one typed is not handed over. ABSENT where names have no price: a page then shows none.
         */
        watchQuote?: (name: string, onItem: (item: Live<NameQuote>) => void) => () => void;
        /**
         * WHAT THE PERSON HAS of the token a name is paid in: now, and whenever it changes. Returns the stop.
         * ABSENT where that is not known: a page then cannot say that a name is more than the person has.
         */
        watchFunds?: (onItem: (item: Live<Amount>) => void) => () => void;
        /**
         * WHY `name` CANNOT BE A NEW ACCOUNT'S NAME, where that is known before anything is asked of the network:
         * a sentence for the person, or null: nothing of the name itself is refused. Asked as the name is typed,
         * for a name that keeps to the rule; a page then has its one action off, with that sentence at the button.
         * (Whether a name is taken is not known so: the network says that.) ABSENT where nothing can say it: such
         * a name is then refused when it is asked for, and its row on the list says so.
         */
        refusal?: (name: string) => Promise<string | null>;
        /**
         * One press of "Create shared account": one transaction of the person's. Resolves when the network has
         * it; rejects with words for a person (a name that is taken, somebody who is not an account).
         */
        create(draft: Draft): Promise<void>;
        /**
         * A SEPARATE ACCOUNT, WITH A PASSKEY OF ITS OWN: not one the person owns, and nothing they can act for
         * from the account they are in. It is made by an invitation the person sends themselves, ON THE PAGE OF
         * THE APP THAT MAKES INVITATIONS: a page of these hooks only leads there. ABSENT where there is no such
         * page to lead to: nothing of it is offered then.
         */
        separate?: {
            /** That page's address, opened knowing that the account is for the person themselves. */
            href: string;
            /**
             * What the network takes for an account made so (not what the person gives the account to start
             * with): now, and whenever it changes. Returns the stop. ABSENT where a page cannot be told it: no
             * figure is drawn then.
             */
            watchFee?: (onItem: (item: Live<Amount>) => void) => () => void;
        };
    };
    /**
     * Asks the dock to go on as `account`. ABSENT where a page cannot ask that. It resolves when the dock was
     * asked; the dock answers nothing, and where it goes on as the account this page is loaded anew.
     */
    switchTo?: (account: string) => Promise<void>;
    /** Whether the dock can be asked that for `account`. ABSENT: for any the page shows. */
    switchable?: (account: string) => boolean;

    /**
     * The shared accounts the person is in, each with its people, its N of M and what waits in it: now, and
     * whenever any of that changes. ABSENT where nothing answers it: the page then lists none.
     */
    watchShared?: (onItem: (item: Live<Group[]>) => void) => () => void;
    /**
     * THE SHARED ACCOUNTS THE PERSON IS INVITED TO. ABSENT where nothing answers it: the page then shows none.
     * `accept` and `decline` are one press, one transaction of the person's; the row shows it on its way and is
     * gone when the network has it (accepted, the account is then among `watchShared`'s).
     */
    invites?: {
        watch(onItem: (item: Live<Invite[]>) => void): () => void;
        accept(account: string): Promise<void>;
        decline(account: string): Promise<void>;
    };
    /**
     * "Review": opens the page of the proposal `id` of `account` (the account's own page), in place of this page;
     * there it is said in full what the proposal would do, with what an approver must know, and there it is
     * approved. THIS PAGE TAKES NO APPROVAL. Rejects, with words for the person, when it was not opened. ABSENT
     * where there is no such page to open: a notice then has no control.
     */
    review?: (account: string, id: number) => Promise<void>;
};

/**
 * A failure's words. What a client plugin answers travels as `kind: words` (rust/psibase_client_plugin `failure`;
 * "chain: " for a refusal of the chain's, "declined: ", ...): the kind is a program's, and a person reads the words.
 * (Only a kind is taken off: words that begin with an account's name and a colon stay whole.)
 */
const KIND = /^(?:declined|chain|unknown-outcome|instance-ended|not-signed-in|host|needs-user|no-place|lost|too-slow|reset|refused|key-replaced|out-of-fuel|not-allowed|vault-locked|vault-apart|other-passkey): /;
export const why = (e: unknown): string => ((e as Error)?.message || String(e)).replace(KIND, "");
