// The contacts app's client plugin (../../client-plugin/api/src/lib.rs), as
// this page calls it. The page is a VIEW of it: every action of the page is
// one of these methods, and what is shown is read again when the plugin
// says it changed. Nothing else is asked of anything.
import type { ClientPluginState } from "@psibase/common-lib";

export type Page = {
    first: number | null;
    after: string | null;
    last: number | null;
    before: string | null;
};

export type Connection<T> = {
    edges: { node: T; cursor: string }[];
    pageInfo: { hasNextPage: boolean; endCursor?: string | null };
};

/** A contact, as the plugin gives it. */
export type Contact = {
    account: string;
    /** The user's own name for it; empty: none. */
    nickname: string;
    note: string;
    /** When it was added: seconds since 1970. */
    added_at: number | string;
    /** What the account says of itself (Profiles); empty: not known. */
    display_name: string;
    /** A path of the profiles app's site; empty: not known. */
    avatar: string;
    /** The few words the account says about itself (Profiles); empty: not known, or none. */
    bio: string;
};

/** What became of `add`, `edit` or `remove`. */
export type Outcome = {
    /** Empty: done. */
    problem: string;
    /** The problem in the plugin's words, shown as they are. */
    text: string;
};

export type Skipped = { account: string; problem: string; text: string };

/** What became of `import_list`. */
export type Imported = {
    /** Not empty: the text was not a list, and `text` says so. */
    problem: string;
    text: string;
    added: number;
    changed: number;
    kept: number;
    skipped: Skipped[];
};

export type Status = {
    contacts: number;
    profiles_on: boolean;
    profiles_refused: boolean;
    waiting: number;
};

/** A request of another app that waits for the user. `what`: "pick", "resolve" or "add" (then `text` is the account, a line break, the nickname offered, a line break, the way back). */
export type Asking = { id: string; app: string; origin: string; what: string; text: string; asked_at: number | string };

/** An app the user let ask which account a name stands for. */
export type Granted = { app: string; what: string; since: number | string };

export type Methods = {
    contacts: { args: { page: Page }; result: Connection<Contact> };
    find: { args: { prefix: string; page: Page }; result: Connection<Contact> };
    contact: { args: { account: string }; result: Contact | null };
    add: {
        args: { account: string; nickname: string; note: string };
        result: Outcome;
    };
    edit: {
        args: { account: string; nickname: string; note: string };
        result: Outcome;
    };
    remove: { args: { account: string }; result: Outcome };
    export_list: { args: Record<string, never>; result: string };
    import_list: { args: { text: string; replace: boolean }; result: Imported };
    status: { args: Record<string, never>; result: Status };
    show_profiles: { args: { on: boolean }; result: boolean };
    made_by_invite: { args: { id: number }; result: boolean };
    permissions: { args: { page: Page }; result: Connection<Granted> };
    revoke: { args: { app: string }; result: null };
    /** One request of another app that waits for the user, by its id; null: none waits under it. */
    pending_request: { args: { id: string }; result: Asking | null };
    /** The user's answer to an app that wants to look up names (`what: "resolve"`): allowed from now on, or not now. */
    answer_request: { args: { id: string; allow: boolean }; result: null };
    /** The user's answer to an app's `pick` (`what: "pick"`): the account of the contact chosen; "": nobody. */
    choose: { args: { id: string; account: string }; result: null };
    /** The user's answer to an app's suggestion of a contact (`what: "add"`). */
    answer_suggestion: { args: { id: string; add: boolean; nickname: string }; result: Outcome };
};

export type Events = {
    contacts_changed: Record<string, never>;
    requests_changed: Record<string, never>;
    permission_changed: { app: string };
};

/**
 * What the page has of the plugin: `clientPlugin<Methods, Events>()` of
 * common-lib is one; the tests give another.
 */
export interface ContactsPlugin {
    call<K extends keyof Methods>(
        method: K,
        args: Methods[K]["args"],
    ): Promise<Methods[K]["result"]>;
    on<K extends keyof Events>(
        event: K,
        handler: (args: Events[K]) => void,
    ): () => void;
    state(): ClientPluginState;
    onState(handler: (state: ClientPluginState) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
}

/** The list is read 20 at a time. */
export const ROWS = 20;

export const pageOf = (first: number, after: string | null = null): Page => ({
    first,
    after,
    last: null,
    before: null,
});
