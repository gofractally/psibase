// THE ONE CONTRACT between this page and Mail's client plugin
// (`../../client-plugin/api/src/lib.rs`, and its `live` schema), and
// NOTHING ELSE this page talks to.
//
// THE FLOW IS ONE WAY. What the page SHOWS it WATCHES: a `watch…` is opened
// and hands the page every answer, now and again whenever what it selects
// changes (a `Live` item). What the person DOES is a call (`Methods`): it
// answers nothing to draw, and what became of it comes as the next item of
// a watch. THERE IS NO CALL THAT READS A FOLDER.
//
// NOTHING TELLS THE PLUGIN OF A NEW LETTER: what a watch says is as of the
// plugin's last read (`read_ms`), and every item says so (`followed` is
// false). `check` has the plugin read again: the page calls it when it
// comes to the front, when the person goes from one place in it to
// another, and when they press Check. Never because time passed.
//
// There are two of it: `live.ts` (the plugin, through the node's library)
// and the tests' own (test/fake-plugin.ts).
//
// In JSON a call's arguments are an object by parameter name (snake case),
// and an id is 32 hex digits.
import type { ClientPluginState } from "@psibase/common-lib";

/**
 * One answer of a watch. `data`: what it selects, as it is now. `error`: it could not be said, in the plugin's
 * words (what was shown before stays). `pending`: it includes a letter that is being sent. `followed`: changes
 * made elsewhere arrive by themselves; false: the page marks itself "Not live".
 */
export type Live<T> = { pending: boolean; followed: boolean; data?: T; error?: string };
/** Stops a watch: nothing more is handed over. */
export type Stop = () => void;

/** A letter as a list shows it: without its text. */
export type Row = {
    id: string;
    from: string;
    to: string;
    subject: string;
    /** How the letter begins. */
    first_line: string;
    /** When it was written, BY ITS WRITER'S WORD: milliseconds since 1970, or any number at all. */
    time_ms: number;
    /** The id of the letter it answers; "": none. */
    in_reply_to: string;
    unread: boolean;
    /** The account sent it here and it is not stored yet. */
    pending: boolean;
};

/** One letter, whole. `body` is plain text: shown as text, never rendered. */
export type Letter = { row: Row; body: string };

export type Inbox = {
    /** The newest first. */
    letters: Row[];
    /** Letters that are there and could not be opened. */
    unopened: number;
    /** When the plugin read it, by this device's clock: milliseconds since 1970. For showing only. */
    read_ms: number;
};

export type Sent = {
    /** The newest first; the ones being sent before the others. */
    letters: Row[];
    read_ms: number;
};

/** What became of a send (`api::sent`). */
export const SENT = 1;
export const NO_KEY = 2;
export const NO_ACCOUNT = 3;
export const KEY_CHANGED = 4;

export type Outcome = { state: number; id: string };

/** WHAT THE PERSON DOES, and nothing else. */
export type Methods = {
    send: { args: { to: string; subject: string; body: string; in_reply_to: string }; result: Outcome };
    mark_read: { args: { id: string }; result: null };
    /** The plugin reads the inbox again (and the letters sent, where it holds them). It fails with why it could not. */
    check: { args: Record<string, never>; result: null };
};

export type Events = Record<string, never>;

/** What the page needs of the plugin: the tests give it one of their own. */
export interface MailPlugin {
    call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]>;

    // ---- what the page shows: watched ----

    /** The letters written to the account; null: not read yet. */
    watchInbox(onItem: (item: Live<Inbox | null>) => void): Stop;
    /** The letters the account wrote; null: not read yet. */
    watchSent(onItem: (item: Live<Sent | null>) => void): Stop;
    /** One letter with its text, by its id; null: the plugin holds no such letter. */
    watchLetter(id: string, onItem: (item: Live<Letter | null>) => void): Stop;

    state(): ClientPluginState;
    onState(handler: (state: ClientPluginState) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
}
