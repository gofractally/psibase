// Mail's client plugin, as this page calls it, and NOTHING ELSE this page
// talks to. THIS IS THE ONE FILE that knows the plugin's signatures: they
// are those of `../../client-plugin/api/src/lib.rs`.
//
// In JSON a record's members are as the Rust names them (snake case), an
// id is 32 hex digits, and arguments are an object by parameter name.
import type { ClientPlugin } from "@psibase/common-lib";

/** A letter as the plugin shows it. */
export type Message = {
    id: string;
    from: string;
    to: string;
    subject: string;
    /** How the letter begins. */
    first_line: string;
    /** Plain text: shown as text, never rendered. */
    body: string;
    /** Milliseconds since 1970: a number, or text where it did not fit one. */
    time_ms: number | string;
    /** The id of the letter it answers; "": none. */
    in_reply_to: string;
    unread: boolean;
};

export type Inbox = {
    /** The newest first. */
    letters: Message[];
    /** Letters that are there and could not be opened. */
    unopened: number;
};

/** What became of a send (`api::sent`). */
export const SENT = 1;
export const NO_KEY = 2;
export const NO_ACCOUNT = 3;
export const KEY_CHANGED = 4;

export type Sent = { state: number; id: string };

export type Methods = {
    inbox: { args: Record<string, never>; result: Inbox };
    sent: { args: Record<string, never>; result: Message[] };
    send: { args: { to: string; subject: string; body: string; in_reply_to: string }; result: Sent };
    mark_read: { args: { id: string }; result: null };
};

export type Events = Record<string, never>;

/** What the page needs of the plugin: the tests give it one of their own. */
export type MailPlugin = Pick<ClientPlugin<Methods, Events>, "call" | "state" | "onState" | "onSession">;
