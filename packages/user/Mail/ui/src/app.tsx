// The page: who is signed in, whether the mail can be opened on this device, and then the mail itself
// (the folders beside the list on a wide frame; one thing at a time on a phone).
//
// IN THE APP'S FRAME (the dock) this page draws no header: the dock's bar says which app this is and who is
// signed in. At the top of a tab of its own, one thin line says so.
import type { ClientPluginState } from "@psibase/common-lib";
import { FileText, Inbox, Mail as MailIcon, OctagonAlert, Pencil, Plus, Send, Settings as Cog, Star, Tag, Trash2, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

import { LineField } from "@/components/fields";
import { hueOf } from "@/lib/format";
import { browserDevice, makeTeller } from "@/lib/notify";
import { type Route, useRoute } from "@/lib/route";
import { Compose } from "@/pages/compose";
import { List, typing } from "@/pages/list";
import { Settings } from "@/pages/settings";
import { Thread } from "@/pages/thread";
import { type Folder, type MailPlugin, type Settings as Kept, type Status, why } from "@/plugin";
import { type Mail, MailContext } from "@/use-mail";

export type AppProps = {
    plugin: MailPlugin;
    /** This page is the top of its tab; false: it is in the app's frame. */
    ownTab: boolean;
    /** Goes to Files (in the dock: the dock opens it; in a tab of its own: a new tab). */
    openFiles: () => void;
    onSignIn: () => void;
    /** Periodic work that stops while the page is not shown. Returns the stop. */
    every: (ms: number, work: () => void) => () => void;
    /** Hears the dock naming a place in this app. */
    onRoute?: (handler: (path: string) => void) => void;
    /** Direct delivery's page side (./carriers.ts), for as long as the mail is shown as one account. Returns the stop. */
    carriers?: (plugin: MailPlugin) => () => void;
};

const ICONS: Record<string, typeof Inbox> = { inbox: Inbox, starred: Star, sent: Send, drafts: FileText, all: MailIcon, spam: OctagonAlert, trash: Trash2 };
const DEFAULTS: Kept = { signature: "", ttl_s: 30 * 86400, read_timer_s: 0, keep_network: true, copy_host: false, keep_device: true, sync_devices: true, notify: "inbox", hide_length: true };

const Screen = ({ title, children }: { title: string; children?: React.ReactNode }) => (
    <main className="screen">
        <MailIcon size={40} aria-hidden />
        <h1>{title}</h1>
        {children}
    </main>
);

const useFolderItems = ({ route, go, onClose }: { route: Route; go: Mail["go"]; onClose: () => void }) => {
    const here = route.at === "list" && !route.query ? route.folder : "";
    const [naming, setNaming] = useState<string | null>(null);
    const item = (folder: Folder) => {
        const Icon = folder.label ? Tag : (ICONS[folder.id] ?? Tag);
        const count = folder.id === "drafts" ? folder.total : folder.unread;
        return (
            <li key={folder.id}>
                <button type="button" className={here === folder.id ? "here" : ""} aria-current={here === folder.id ? "page" : undefined} data-folder={folder.id} onClick={() => (go({ at: "list", folder: folder.id, query: "" }), onClose())}>
                    <Icon size={18} style={folder.label ? { color: `hsl(${folder.hue || hueOf(folder.name)} 55% 50%)` } : undefined} />
                    <span>{folder.name}</span>
                    {count > 0 && <b>{count}</b>}
                </button>
            </li>
        );
    };
    return { item, naming, setNaming };
};

const Side = ({ mail, open, onClose }: { mail: Mail; open: boolean; onClose: () => void }) => {
    const { folders, route, go, plugin, run } = mail;
    const { item, naming, setNaming } = useFolderItems({ route, go, onClose });
    const create = () => {
        const name = (naming ?? "").trim();
        if (!name) return setNaming(null);
        void run(plugin.call("label_create", { name, hue: hueOf(name) })).then((ok) => ok && setNaming(null));
    };
    return (
        <>
            {open && <div className="shade" onClick={onClose} />}
            <nav className={`side${open ? " open" : ""}`} aria-label="Folders">
                <button type="button" className="primary write" onClick={() => (go({ at: "compose", draft: "", reply: "", how: "reply", folder: "inbox", to: "" }), onClose())}>
                    <Pencil size={18} /> Write
                </button>
                <ul>{folders.filter((f) => !f.label).map(item)}</ul>
                <h2>
                    Labels
                    <button type="button" className="icon" aria-label="New label" onClick={() => setNaming("")}>
                        <Plus size={16} />
                    </button>
                </h2>
                {naming !== null && (
                    <div className="new-label">
                        <LineField words="New label" value={naming} maxLength={48} autoFocus onChange={(event) => setNaming(event.target.value)} onKeyDown={(event) => (event.key === "Enter" ? create() : event.key === "Escape" && setNaming(null))} />
                        <button type="button" className="icon" aria-label="Cancel" onClick={() => setNaming(null)}>
                            <X size={16} />
                        </button>
                    </div>
                )}
                <ul>{folders.filter((f) => f.label).map(item)}</ul>
                <span className="grow" />
                <ul>
                    <li>
                        <button type="button" className={route.at === "settings" ? "here" : ""} onClick={() => (go({ at: "settings" }), onClose())}>
                            <Cog size={18} />
                            <span>Settings</span>
                        </button>
                    </li>
                </ul>
            </nav>
        </>
    );
};

const Knocks = ({ plugin, version }: { plugin: MailPlugin; version: number }) => {
    const [from, setFrom] = useState<string[]>([]);
    useEffect(() => void plugin.call("knocks", {}).then(setFrom, () => undefined), [plugin, version]);
    if (from.length === 0) return null;
    return (
        <aside className="knocks" role="status" data-knocks={from.join(" ")}>
            <p>
                <b>{from.join(", ")}</b> {from.length === 1 ? "wanted" : "wanted"} to write to you before your mail was set up. It is now: what they wrote arrives as soon as they are next here.
            </p>
            <button type="button" className="quiet" onClick={() => void plugin.call("knock_seen", { from }).then(() => setFrom([]), () => undefined)}>
                Got it
            </button>
        </aside>
    );
};

const Shell = ({ plugin, user, status, ownTab, openFiles, every, onRoute, carriers }: { plugin: MailPlugin; user: string; status: Status; ownTab: boolean; openFiles: () => void; every: AppProps["every"]; onRoute?: AppProps["onRoute"]; carriers?: AppProps["carriers"] }) => {
    const [route, go] = useRoute();
    const [folders, setFolders] = useState<Folder[]>([]);
    const [settings, setSettings] = useState<Kept>(DEFAULTS);
    const [version, setVersion] = useState(0);
    const [menu, setMenu] = useState(false);
    const [toast, setToast] = useState("");
    const timer = useRef<ReturnType<typeof setTimeout>>(undefined);

    const say = useCallback((words: string) => {
        setToast(words);
        clearTimeout(timer.current);
        timer.current = setTimeout(() => setToast(""), 5000);
    }, []);
    const run = useCallback(
        (work: Promise<unknown>, done?: string) =>
            work.then(
                () => (done && say(done), true),
                (error) => (say(why(error)), false),
            ),
        [say],
    );
    useEffect(() => plugin.on("changed", () => setVersion((n) => n + 1)), [plugin]);
    // New mail the person asked to be told of (the plugin says which): here while the page is shown, else by the device where it may.
    useEffect(() => {
        const open = (thread: string) => go(thread ? { at: "thread", thread, folder: "inbox", query: "" } : { at: "list", folder: "inbox", query: "" });
        return plugin.on("arrived", makeTeller({ device: browserDevice(ownTab), say, open }));
    }, [plugin, ownTab, say, go]);
    useEffect(() => void plugin.call("folders", {}).then(setFolders, () => undefined), [plugin, version]);
    useEffect(() => void plugin.call("settings", {}).then(setSettings, () => undefined), [plugin]);
    // New mail is looked for while the page is shown.
    useEffect(() => every(15_000, () => void plugin.call("sync", {}).catch(() => undefined)), [plugin, every]);
    // Mail between two who are both here goes directly, with no transaction: the browser's part of that.
    useEffect(() => carriers?.(plugin), [plugin, carriers]);
    useEffect(() => onRoute?.((path) => {
        const url = new URL(path, window.location.origin);
        window.history.pushState(null, "", url.pathname + url.search);
        window.dispatchEvent(new PopStateEvent("popstate"));
    }), [onRoute]);

    // The keys that go somewhere: c writes; g then i, s, t, d go to a folder.
    const pending = useRef(0);
    useEffect(() => {
        const heard = (event: KeyboardEvent) => {
            if (typing(event)) return;
            const went = (to: Route) => (event.preventDefault(), go(to));
            if (Date.now() - pending.current < 1500) {
                pending.current = 0;
                const folder = { i: "inbox", s: "starred", t: "sent", d: "drafts", a: "all" }[event.key];
                if (folder) return went({ at: "list", folder, query: "" });
            }
            if (event.key === "g") return void (pending.current = Date.now());
            if (event.key === "c") return went({ at: "compose", draft: "", reply: "", how: "reply", folder: "inbox", to: "" });
        };
        window.addEventListener("keydown", heard);
        return () => window.removeEventListener("keydown", heard);
    }, [go]);

    const mail: Mail = { plugin, user, status, folders, settings, version, route, go, say, run, ownTab, openFiles };
    return (
        <MailContext.Provider value={mail}>
            <div className={`mail at-${route.at}`} data-user={user}>
                {ownTab && (
                    <header className="own">
                        <MailIcon size={18} /> <b>ChainMail</b> <span className="grow" /> {user}
                    </header>
                )}
                <div className="panes">
                    <Side mail={mail} open={menu} onClose={() => setMenu(false)} />
                    <main>
                        {route.at !== "compose" && <Knocks plugin={plugin} version={version} />}
                        {route.at === "list" && <List onMenu={() => setMenu(true)} />}
                        {route.at === "thread" && <Thread key={route.thread} />}
                        {route.at === "compose" && <Compose key={`${route.draft}.${route.reply}.${route.how}`} />}
                        {route.at === "settings" && <Settings onSaved={setSettings} />}
                    </main>
                </div>
                {route.at === "list" && (
                    <button type="button" className="primary fab" aria-label="Write a message" onClick={() => go({ at: "compose", draft: "", reply: "", how: "reply", folder: "inbox", to: "" })}>
                        <Pencil size={22} />
                    </button>
                )}
                {toast && (
                    <p className="toast" role="status">
                        {toast}
                    </p>
                )}
            </div>
        </MailContext.Provider>
    );
};

export const App = ({ plugin, ownTab, openFiles, onSignIn, every, onRoute, carriers }: AppProps) => {
    const [state, setState] = useState<ClientPluginState>(() => plugin.state());
    useEffect(() => plugin.onState(setState), [plugin]);
    const user = state.status === "starting" ? undefined : state.user;
    const [opened, setOpened] = useState<{ user: string; session: number; status?: Status; error?: string } | null>(null);
    const [asked, setAsked] = useState(0);
    const running = useRef(false);
    const again = useCallback(() => setAsked((n) => n + 1), []);

    useEffect(() => plugin.onSession(again), [plugin, again]);
    useEffect(
        () =>
            plugin.on("status", () => {
                // (What the plugin says of itself changed: the counts, or whether the mail is open.)
                void plugin.call("status", {}).then((status) => setOpened((was) => (was && was.user === status.user && was.status ? { ...was, status } : was)), () => undefined);
            }),
        [plugin],
    );
    useEffect(() => {
        if (!user || running.current) return;
        const session = state.session;
        running.current = true;
        void plugin
            .call("open", {})
            .then(
                (status) => setOpened({ user, session, status }),
                (error) => setOpened({ user, session, error: why(error) }),
            )
            .finally(() => (running.current = false));
    }, [plugin, user, state.session, asked]);
    // The account's keys are set up shortly after it first signs in: the page asks again by itself until they are.
    const waiting = !!user && opened?.user === user && opened.status?.keys === "no-roots";
    useEffect(() => {
        if (!waiting) return;
        const timer = setTimeout(again, 3000);
        return () => clearTimeout(timer);
    }, [waiting, again, opened]);

    if (user === undefined) return <Screen title="ChainMail" />;
    if (!user)
        return (
            <Screen title="Sign in to read your mail">
                <p>Mail between accounts of this network, sealed so that only the people it is for can read it.</p>
                {ownTab && (
                    <button type="button" className="primary" onClick={onSignIn}>
                        Sign in
                    </button>
                )}
            </Screen>
        );
    const found = opened && opened.user === user && opened.session === state.session ? opened : null;
    if (!found) return <Screen title="Opening your mail…" />;
    if (found.error)
        return (
            <Screen title="Your mail could not be opened">
                <p role="alert">{found.error}</p>
                <button type="button" className="primary" onClick={again}>
                    Try again
                </button>
            </Screen>
        );
    const status = found.status!;
    if (status.keys === "other-passkey")
        return (
            <Screen title="This device cannot open your mail">
                <p data-keys="other-passkey">The passkey on this device is not the one your account's mail is sealed for. Sign in with the passkey you first used for {user}, and your mail opens.</p>
                <button type="button" className="primary" onClick={again}>
                    Try again
                </button>
            </Screen>
        );
    if (!status.open)
        return (
            <Screen title="Setting up your mail…">
                <p data-keys="no-roots">Your account is being given the keys that seal its mail. This takes a moment the first time.</p>
            </Screen>
        );
    return <Shell key={`${user}.${state.session}`} plugin={plugin} user={user} status={status} ownTab={ownTab} openFiles={openFiles} every={every} onRoute={onRoute} carriers={carriers} />;
};
