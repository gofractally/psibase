// THE ONE CONTRACT between this app's pages and its client plugin
// (../../client-plugin/api/src/lib.rs, and its `live` schema).
//
// THE FLOW IS ONE WAY. What a page SHOWS it WATCHES: a `watch…` is opened and
// hands the page every answer, now and again whenever what it selects
// changes (a `Live` item). What the person DOES is a call (`Methods`): it
// resolves when it was taken, or with the plugin's sentence, and answers
// nothing to draw: what became of it comes as the next item of a watch.
// THERE IS NO CALL THAT READS, and no event that says "something changed".
//
// There are two of it: `live.ts` (the plugin, through the node's library)
// and the tests' own (test/fake-plugin.ts).
import type { ClientPluginState } from "@psibase/common-lib";

/**
 * One answer of a watch. `data`: what it selects, as it is now. `error`: it could not be said, in words for a
 * person (what was shown before stays). `pending`: it includes what the network has not yet said. `followed`:
 * changes made elsewhere arrive by themselves; false: the page says "Not live".
 */
export type Live<T> = { pending: boolean; followed: boolean; data?: T; error?: string };
/** Stops a watch: nothing more is handed over. */
export type Stop = () => void;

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

/** A window of the list: `first` contacts after the first `skip`, of all or of those whose nickname begins with `prefix`. */
export type Window = { skip: number; first: number; prefix: string | null };

/** What a window of the list is answered with: its rows, how many there are in all, and what stands above and below the list. */
export type Listed = { status: Status; contacts: Contact[]; total: number };

/** WHAT THE PERSON DOES, and nothing else. */
export type Methods = {
    add: {
        args: { account: string; nickname: string; note: string };
        result: Outcome;
    };
    edit: {
        args: { account: string; nickname: string; note: string };
        result: Outcome;
    };
    remove: { args: { account: string }; result: Outcome };
    /** "Save my contacts as a file": the text of the file. */
    export_list: { args: Record<string, never>; result: string };
    import_list: { args: { text: string; replace: boolean }; result: Imported };
    /** "Show them" / "Stop showing them". It fails where Profiles has not let Contacts read. */
    show_profiles: { args: { on: boolean }; result: null };
    /** The welcome's question to the invite app: whether that invite made the account that is signed in. */
    made_by_invite: { args: { id: number }; result: boolean };
    revoke: { args: { app: string }; result: null };
    /** The user's answer to an app that wants to look up names (`what: "resolve"`): allowed from now on, or not now. */
    answer_request: { args: { id: string; allow: boolean }; result: null };
    /** The user's answer to an app's `pick` (`what: "pick"`): the account of the contact chosen; "": nobody. */
    choose: { args: { id: string; account: string }; result: null };
    /** The user's answer to an app's suggestion of a contact (`what: "add"`). */
    answer_suggestion: { args: { id: string; add: boolean; nickname: string }; result: Outcome };
};

export interface ContactsPlugin {
    call<K extends keyof Methods>(
        method: K,
        args: Methods[K]["args"],
    ): Promise<Methods[K]["result"]>;

    // ---- what a page shows: watched ----

    /** A window of the list, with the count and whether profiles are shown. */
    watchList(window: Window, onItem: (item: Live<Listed>) => void): Stop;
    /** One contact, by its account; null: it is not in the list. */
    watchContact(account: string, onItem: (item: Live<Contact | null>) => void): Stop;
    /** The apps the user let ask which account a name stands for. */
    watchPermissions(onItem: (item: Live<Granted[]>) => void): Stop;
    /** One request of another app that waits for the user, by its id; null: none waits under it (any more). */
    watchRequest(id: string, onItem: (item: Live<Asking | null>) => void): Stop;

    state(): ClientPluginState;
    onState(handler: (state: ClientPluginState) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
}

/** The list is shown 20 at a time. */
export const ROWS = 20;
/** The most rows one window has (the plugin's `MAX_WINDOW`): a longer list is watched in several. */
export const MAX_WINDOW = 200;

/** The windows that together show the first `shown` contacts of what `prefix` finds. */
export const windowsFor = (shown: number, prefix: string | null): Window[] => {
    const windows: Window[] = [];
    for (let skip = 0; skip < Math.max(shown, 1); skip += MAX_WINDOW) windows.push({ skip, first: Math.min(MAX_WINDOW, Math.max(shown, 1) - skip), prefix });
    return windows;
};

/**
 * THE FIRST `shown` CONTACTS of the list (or of what `prefix` finds), watched: one window, or several where more is
 * shown than a window holds; answered whole, once every window has said, and again whenever one says more.
 */
export const watchRows = (plugin: ContactsPlugin, shown: number, prefix: string | null, onItem: (item: Live<Listed>) => void): Stop => {
    const windows = windowsFor(shown, prefix);
    const parts: (Listed | undefined)[] = windows.map(() => undefined);
    const flags = windows.map(() => ({ pending: false, followed: true }));
    const stops = windows.map((window, at) =>
        plugin.watchList(window, (item) => {
            flags[at] = { pending: item.pending, followed: item.followed };
            const pending = flags.some((flag) => flag.pending);
            const followed = flags.every((flag) => flag.followed);
            if (item.error !== undefined) return onItem({ pending, followed, error: item.error });
            parts[at] = item.data;
            if (parts.some((part) => part === undefined)) return;
            const all = parts as Listed[];
            onItem({ pending, followed, data: { status: all[0].status, contacts: all.flatMap((part) => part.contacts), total: all[0].total } });
        }),
    );
    return () => stops.forEach((stop) => stop());
};
