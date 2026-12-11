// The plugin, as the page's components reach it: who is signed in, the
// plugin's events as counters (a list that shows something reads it again
// when its counter moves), one read, and one command.
import type { ClientPluginState } from "@psibase/common-lib";

import { type ReactNode, createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";

import { type EventName, type ForumPlugin, type Methods, type Person, why } from "@/plugin";
import { toast } from "@shared/shadcn/ui/sonner";

type Forum = {
    plugin: ForumPlugin;
    /**
     * A read asked BEFORE the part of the screen that shows it exists (a
     * topic's first posts, with the topic itself): whoever asks the same
     * next is given this answer, once, unless the plugin told an event since.
     */
    ahead: ForumPlugin["call"];
    state: ClientPluginState;
    /** Signed in: the account; nobody: ""; not known yet: undefined. */
    user: string | undefined;
    /** What Profiles says of an account, asked once for each. */
    person: (account: string) => Promise<Person>;
    known: (account: string) => Person | undefined;
};

const Context = createContext<Forum | null>(null);

export const useForum = (): Forum => {
    const forum = useContext(Context);
    if (!forum) throw new Error("no forum plugin");
    return forum;
};

/** Everything below is drawn again from nothing when the session changes: what was read is void. */
const Session = ({ plugin, state, children }: { plugin: ForumPlugin; state: ClientPluginState; children: ReactNode }) => {
    const people = useRef(new Map<string, Promise<Person>>());
    const answered = useRef(new Map<string, Person>());
    const forum = useMemo<Forum>(
        () => ({
            plugin,
            ahead: "ahead" in plugin ? (plugin as ReturnType<typeof sharingReads>).ahead : plugin.call.bind(plugin),
            state,
            user: state.status === "starting" ? undefined : state.user,
            person: (account) => {
                let asked = people.current.get(account);
                if (!asked) {
                    asked = plugin.call("person", { account }).then(
                        (person) => {
                            answered.current.set(account, person);
                            return person;
                        },
                        // No profile to show is not a fault of the page.
                        () => ({ account, display_name: "", bio: "", avatar: "" }),
                    );
                    people.current.set(account, asked);
                }
                return asked;
            },
            known: (account) => answered.current.get(account),
        }),
        [plugin, state],
    );
    return <Context.Provider value={forum}>{children}</Context.Provider>;
};

/** The plugin's events: any of them may mean that what a read answers has changed. */
const EVENTS: EventName[] = ["changed", "noticed", "membership_changed", "settings_changed", "local_changed"];

/** The reads that take no cursor of the moment and change nothing: the ones two parts of a screen ask at once. */
const SHARED_READS = new Set<keyof Methods>(["communities", "my_communities", "community", "topics", "topic", "posts", "members", "member", "notifications"]);

/**
 * The plugin, with ONE request for a read that is asked twice at once.
 *
 * Two parts of a screen ask the same thing (the bar and the directory both
 * ask for the user's communities; a list is asked again when the session's
 * user becomes known), and each such read is a round trip to the node, or
 * two. A read that is out is shared with whoever asks the same thing with
 * the same arguments, as long as the plugin has told NO event since it was
 * sent: an event may mean the answer on its way is already old, and the
 * read after it is then made anew. Nothing is kept once it is answered.
 */
export const sharingReads = (plugin: ForumPlugin): ForumPlugin & { ahead: ForumPlugin["call"] } => {
    /** `kept`: asked ahead of whoever will want it ([`ahead`]); it stays for that one asker after it is answered. */
    const out = new Map<string, { read: Promise<unknown>; kept: boolean }>();
    const stops = EVENTS.map((event) => plugin.on(event, () => out.clear()));
    void stops; // (the plugin and this page end together)
    const ask = (method: keyof Methods, args: object, keep: boolean): Promise<unknown> => {
        if (!SHARED_READS.has(method)) return plugin.call(method, args as never);
        const key = `${plugin.state().session}:${plugin.state().user}:${method}:${JSON.stringify(args)}`;
        const asked = out.get(key);
        if (asked) {
            // One asker takes what was asked ahead; after that it is asked anew.
            if (asked.kept && !keep) out.delete(key);
            return asked.read;
        }
        const read = plugin.call(method, args as never);
        const entry = { read, kept: keep };
        out.set(key, entry);
        const forget = () => {
            if (out.get(key) === entry) out.delete(key);
        };
        if (keep) {
            // Not wanted after all (the screen was left), or refused: forgotten.
            read.then(() => void setTimeout(forget, AHEAD_MS), forget);
        } else read.then(forget, forget);
        return read;
    };
    const call = ((method, args) => ask(method, args, false)) as ForumPlugin["call"];
    const ahead = ((method, args) => ask(method, args, true)) as ForumPlugin["call"];
    return { call, ahead, on: plugin.on.bind(plugin), state: plugin.state.bind(plugin), onState: plugin.onState.bind(plugin), onSession: plugin.onSession.bind(plugin) };
};

/** For how long an answer asked ahead waits for its asker. */
const AHEAD_MS = 3000;

export const ForumProvider = ({ plugin: given, children }: { plugin: ForumPlugin; children: ReactNode }) => {
    const plugin = useMemo(() => sharingReads(given), [given]);
    const [state, setState] = useState<ClientPluginState>(() => plugin.state());
    const [session, setSession] = useState(0);
    useEffect(() => {
        const stops = [plugin.onState(setState), plugin.onSession(() => setSession((n) => n + 1))];
        return () => stops.forEach((stop) => stop());
    }, [plugin]);
    return (
        <Session key={session} plugin={plugin} state={state}>
            {children}
        </Session>
    );
};

/**
 * Counts the plugin's events named in `events` (a list with commas) about
 * `community` (undefined: any) and, for `changed`, about `topic`
 * (undefined: any; an event about no one topic counts for every topic).
 */
export const useVersion = (events: string, community?: number, topic?: number): number => {
    const { plugin } = useForum();
    const [version, setVersion] = useState(0);
    useEffect(() => {
        const stops = (events.split(",") as EventName[]).map((event) =>
            plugin.on(event, (told) => {
                if (community !== undefined && told.community !== community) return;
                if (event === "changed" && topic !== undefined) {
                    const about = (told as { topic: number }).topic;
                    if (about !== 0 && about !== topic) return;
                }
                setVersion((n) => n + 1);
            }),
        );
        return () => stops.forEach((stop) => stop());
    }, [plugin, events, community, topic]);
    return version;
};

/**
 * One answer of the plugin. `read` null: not asked (yet). Another `key` is
 * another question; another `version` asks the same one again and keeps
 * what is shown meanwhile.
 */
export const useRead = <T,>(read: (() => Promise<T>) | null, key: string, version = 0) => {
    const [got, setGot] = useState<{ key: string; value: T } | null>(null);
    const [error, setError] = useState<{ key: string; text: string } | null>(null);
    const latest = useRef(read);
    latest.current = read;
    const reading = useRef(0);
    const enabled = read !== null;
    useEffect(() => {
        const read = latest.current;
        if (!read) return;
        const mine = ++reading.current;
        read().then(
            (value) => {
                if (mine !== reading.current) return;
                setGot({ key, value });
                setError(null);
            },
            (failure) => {
                if (mine === reading.current) setError({ key, text: why(failure) });
            },
        );
    }, [key, version, enabled]);
    const value = got?.key === key ? got.value : undefined;
    const said = error?.key === key ? error.text : null;
    return { value, error: said, loading: enabled && value === undefined && !said };
};

/**
 * A command of the plugin. While it is out the control that sent it shows
 * that it waits; when it is refused the plugin's own words are shown. What
 * the command changed is NOT taken from its return: the lists read again
 * when the plugin's event comes.
 */
export const useCommand = () => {
    const [pending, setPending] = useState(false);
    const alive = useRef(true);
    useEffect(() => {
        alive.current = true;
        return () => {
            alive.current = false;
        };
    }, []);
    const run = useCallback(async <T,>(command: () => Promise<T>): Promise<{ ok: true; value: T } | { ok: false }> => {
        setPending(true);
        try {
            return { ok: true, value: await command() };
        } catch (failure) {
            toast.error(why(failure));
            return { ok: false };
        } finally {
            if (alive.current) setPending(false);
        }
    }, []);
    return { run, pending };
};

/** What Profiles says of an account; undefined until it has answered. */
export const usePerson = (account: string): Person | undefined => {
    const { person, known } = useForum();
    const [got, setGot] = useState<Person | undefined>(() => known(account));
    useEffect(() => {
        let wanted = true;
        if (!account) return;
        void person(account).then((answer) => {
            if (wanted) setGot(answer);
        });
        return () => {
            wanted = false;
        };
    }, [account, person]);
    return got?.account === account ? got : known(account);
};
