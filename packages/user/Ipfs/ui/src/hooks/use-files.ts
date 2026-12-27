// The page's state: what the client plugin answered last, kept current by
// its events. Subscribe first, then read (client-plugins.md, "Adopting the
// host in a web page").
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { type ClientPluginState, notEntered } from "@psibase/common-lib";

import {
    type Begun,
    type Plan,
    cancel,
    list,
    open,
    publish,
    send,
    uploads as readUploads,
} from "@/lib/files";
import type { Entry, FilesPlugin, Opened, Upload } from "@/lib/plugin";
import {
    type Asked,
    type Place,
    type SiteNote,
    askedOf,
    folderAddress,
    namesOf,
    placeOf,
    sameAccount,
    why,
    whyNotPublished,
} from "@/lib/words";

/** The folders known under each folder of the account shown: what the tree draws. */
export type Tree = Record<string, string[]>;

/** A dropped folder that waits for its files to be stored, then is published. */
export type Waiting = {
    key: string;
    name: string;
    path: string;
    ids: string[];
    /** Why the last step failed; empty: it did not. */
    error: string;
    busy: boolean;
};

export type Files = ReturnType<typeof useFiles>;

const foldersOf = (entries: Entry[]) =>
    entries.filter((entry) => entry.kind === "folder").map((entry) => entry.name);

export const useFiles = (plugin: FilesPlugin) => {
    const [status, setStatus] = useState<ClientPluginState>(() => plugin.state());
    const [session, setSession] = useState(0);
    const [place, setPlace] = useState<Place | null>(() =>
        placeOf(window.location.pathname),
    );
    const [opened, setOpened] = useState<Opened | null>(null);
    const [entries, setEntries] = useState<Entry[]>([]);
    const [tree, setTree] = useState<Tree>({});
    const [failure, setFailure] = useState<string | null>(null);
    const [uploads, setUploads] = useState<Upload[]>([]);
    const [waiting, setWaiting] = useState<Waiting[]>([]);
    const [faults, setFaults] = useState<Record<string, string>>({});
    const [busy, setBusy] = useState<Record<string, boolean>>({});
    const [publishing, setPublishing] = useState(false);
    const [siteNote, setSiteNote] = useState<SiteNote | null>(null);

    /** The uploads this page began or was given the file of again. */
    const mine = useRef(new Map<string, Begun>());
    const stopped = useRef(new Set<string>());
    const [hidden, setHidden] = useState<Set<string>>(new Set());
    const loads = useRef(0);
    const loading = useRef(false);
    const shown = useRef<Place | null>(null);
    const known = useRef<{ account: string; tree: Tree }>({ account: "", tree: {} });

    const user = status.status === "starting" ? undefined : status.user;

    // ---- where the page is ----

    const go = useCallback((account: string, path: string, replace = false) => {
        const address = folderAddress(account, path);
        if (address !== window.location.pathname)
            window.history[replace ? "replaceState" : "pushState"](null, "", address);
        setPlace({ account, path });
    }, []);

    useEffect(() => {
        const back = () => setPlace(placeOf(window.location.pathname));
        window.addEventListener("popstate", back);
        return () => window.removeEventListener("popstate", back);
    }, []);

    // `/`, signed in: your own files.
    useEffect(() => {
        if (!place && user) go(user, "/", true);
    }, [place, user, go]);

    // ---- the open folder ----

    const note = useCallback((account: string, path: string, found: Entry[] | null) => {
        // (One account by NUMBER: the address may have its name, and the plugin answers the text of its number.)
        if (!sameAccount(known.current.account, account)) known.current = { account, tree: {} };
        const next = { ...known.current.tree };
        if (found) next[path] = foldersOf(found);
        else delete next[path];
        known.current.tree = next;
        setTree(next);
    }, []);

    /** Opens the folder of the address; the folders above it once, for the tree. */
    const load = useCallback(
        async (to: Place) => {
            const mark = ++loads.current;
            loading.current = true;
            setFailure(null);
            try {
                if (!sameAccount(known.current.account, to.account)) {
                    known.current = { account: to.account, tree: {} };
                    setTree({});
                }
                const names = namesOf(to.path);
                for (let depth = 0; depth < names.length; depth++) {
                    const above = `/${names.slice(0, depth).join("/")}`;
                    if (known.current.tree[above]) continue;
                    const answer = await open(plugin, to.account, above);
                    if (mark !== loads.current) return;
                    if (!answer.found) break;
                    note(to.account, above, await list(plugin));
                    if (mark !== loads.current) return;
                }
                const answer = await open(plugin, to.account, to.path);
                const found = answer.found ? await list(plugin) : [];
                if (mark !== loads.current) return;
                note(answer.account, answer.path, answer.found ? found : null);
                shown.current = { account: answer.account, path: answer.path };
                setEntries(found);
                setOpened(answer);
            } catch (error) {
                if (mark !== loads.current) return;
                setFailure(why(error));
            } finally {
                if (mark === loads.current) loading.current = false;
            }
        },
        [plugin, note],
    );

    /** The plugin read the open folder again: list it again. */
    const relist = useCallback(
        async (account: string, path: string) => {
            const now = shown.current;
            if (loading.current || !now || !sameAccount(now.account, account) || now.path !== path)
                return;
            const mark = loads.current;
            try {
                const answer = await plugin.call("folder", {});
                const found = answer.found ? await list(plugin) : [];
                if (mark !== loads.current || !sameAccount(answer.account, account) || answer.path !== path)
                    return;
                note(account, path, answer.found ? found : null);
                setEntries(found);
                setOpened(answer);
            } catch {
                // The next event, or the next visit, reads it again.
            }
        },
        [plugin, note],
    );

    // ---- the uploads ----

    const reading = useRef({ now: false, again: false });
    const relistUploads = useCallback(async () => {
        if (reading.current.now) {
            reading.current.again = true;
            return;
        }
        reading.current.now = true;
        try {
            do {
                reading.current.again = false;
                setUploads(await readUploads(plugin));
            } while (reading.current.again);
        } catch {
            // Read again at the next event.
        } finally {
            reading.current.now = false;
        }
    }, [plugin]);

    // Subscribe first, then read.
    useEffect(() => {
        const stops = [
            plugin.on("folder_changed", ({ account, path }) => void relist(account, path)),
            plugin.on("upload_changed", () => void relistUploads()),
            plugin.onState(setStatus),
            // Another account, or the plugin was started again: everything read is void.
            plugin.onSession(() => {
                mine.current.clear();
                known.current = { account: "", tree: {} };
                setTree({});
                setWaiting([]);
                setSession((n) => n + 1);
            }),
        ];
        return () => stops.forEach((stop) => stop());
    }, [plugin, relist, relistUploads]);

    useEffect(() => {
        if (user === undefined || !place) return;
        setOpened(null);
        // (What was said under the banner was said of the folder that was open.)
        setSiteNote(null);
        void load(place);
    }, [place, user, session, load]);

    useEffect(() => {
        if (user) void relistUploads();
        else setUploads([]);
    }, [user, session, relistUploads]);

    // ---- the account's website ----

    const openedNow = useRef<Opened | null>(null);
    openedNow.current = opened;
    const publishingNow = useRef(false);

    /**
     * PUBLISH, pressed in the banner: the one call of `publish_site`, made
     * here and nowhere else. NOTHING BUT THAT PRESS LEADS HERE: no address,
     * query string or message publishes (the address selects what is
     * shown, never an act). What is handed over is the id the banner was
     * drawn from; the plugin compares it and publishes what it reads at
     * `/site` itself. The plugin reads the folder again when its
     * transaction has ended (`folder_changed`), and with it what the
     * address shows: nothing is read on a timer.
     *
     * Where it did not publish: another app's question is shown as that
     * app's sentence; anything else in plain words, and the folder is read
     * again, so that the banner shows what the next press would publish.
     */
    const publishSite = useCallback(async () => {
        const now = openedNow.current;
        if (publishingNow.current || !now || !now.mine || now.site_kept === "") return;
        publishingNow.current = true;
        setPublishing(true);
        setSiteNote(null);
        try {
            await plugin.call("publish_site", { folder: now.site_kept });
        } catch (error) {
            const asked = askedOf(error);
            // (Which app is not signed in as which account, where that is why: the host's fields, by the library's reader.)
            setSiteNote(asked ? { text: asked.sentence, asked } : { text: whyNotPublished(error, notEntered(error)) });
            // (Only while that folder is still the one shown: another one opened meanwhile stands.)
            const at = shown.current;
            if (!asked && at && at.account === now.account && at.path === now.path) await load(at);
        } finally {
            publishingNow.current = false;
            setPublishing(false);
        }
    }, [plugin, load]);

    /** The one button beside another app's question: the library goes to that app's page. */
    const proceed = useCallback((asked: Asked) => plugin.proceed({ hop: asked.hop }), [plugin]);

    // ---- sending ----

    const fault = (id: string, text: string | null) =>
        setFaults((was) => {
            const next = { ...was };
            if (text) next[id] = text;
            else delete next[id];
            return next;
        });
    const working = (id: string, on: boolean) =>
        setBusy((was) => ({ ...was, [id]: on }));

    /** A dropped folder whose files are all stored: the one publish. */
    const settle = useCallback(
        async (tree: Waiting) => {
            const files = tree.ids.map((id) => mine.current.get(id));
            if (files.some((file) => !file)) return;
            const state = await Promise.all(
                tree.ids.map((id) => plugin.call("upload", { id })),
            );
            if (state.some((upload) => upload?.state !== "done")) return;
            setWaiting((was) =>
                was.map((w) => (w.key === tree.key ? { ...w, busy: true, error: "" } : w)),
            );
            try {
                await publish(
                    plugin,
                    { name: tree.name, path: tree.path, files: [] },
                    files as Begun[],
                );
                setWaiting((was) => was.filter((w) => w.key !== tree.key));
            } catch (error) {
                setWaiting((was) =>
                    was.map((w) =>
                        w.key === tree.key ? { ...w, busy: false, error: why(error) } : w,
                    ),
                );
            }
        },
        [plugin],
    );

    const waitingRef = useRef<Waiting[]>([]);
    waitingRef.current = waiting;

    const sendOne = useCallback(
        async (id: string) => {
            const begun = mine.current.get(id);
            if (!begun) return;
            fault(id, null);
            working(id, true);
            try {
                await send(plugin, id, begun.file, () => stopped.current.has(id));
            } catch (error) {
                fault(id, why(error));
            } finally {
                working(id, false);
            }
        },
        [plugin],
    );

    /** Dialog 2's Upload: each file is sent, one after another; then each folder is published. */
    const start = useCallback(
        async (begun: Begun[], plan: Plan) => {
            for (const one of begun) mine.current.set(one.id, one);
            const trees: Waiting[] = plan.trees.map((tree, index) => ({
                key: `${Date.now()}-${index}`,
                name: tree.name,
                path: tree.path,
                ids: begun.filter((one) => one.tree === index).map((one) => one.id),
                error: "",
                busy: false,
            }));
            setWaiting((was) => [...was, ...trees]);
            void relistUploads();
            for (const one of begun) await sendOne(one.id);
            for (const tree of trees) await settle(tree);
        },
        [sendOne, settle, relistUploads],
    );

    /** Continue: `upload_next` again. `file`: the file, chosen again, of an upload this page did not begin. */
    const resume = useCallback(
        async (upload: Upload, file?: Blob) => {
            if (file)
                mine.current.set(upload.id, {
                    id: upload.id,
                    file,
                    path: upload.path,
                    name: upload.path,
                    size: file.size,
                    handle: upload.handle,
                });
            stopped.current.delete(upload.id);
            await sendOne(upload.id);
            for (const tree of waitingRef.current)
                if (tree.ids.includes(upload.id)) await settle(tree);
        },
        [sendOne, settle],
    );

    const drop = useCallback(
        async (ids: string[]) => {
            ids.forEach((id) => stopped.current.add(id));
            await cancel(plugin, ids);
            ids.forEach((id) => {
                mine.current.delete(id);
                fault(id, null);
            });
            void relistUploads();
        },
        [plugin, relistUploads],
    );

    /** Cancel: a file of a dropped folder takes the folder's other files with it. */
    const stop = useCallback(
        async (id: string) => {
            const tree = waitingRef.current.find((w) => w.ids.includes(id));
            if (tree) setWaiting((was) => was.filter((w) => w.key !== tree.key));
            await drop(tree ? tree.ids : [id]);
        },
        [drop],
    );

    const hide = useCallback(
        (ids: string[]) => setHidden((was) => new Set([...was, ...ids])),
        [],
    );

    const strip = useMemo(
        () =>
            uploads
                .filter(
                    (upload) =>
                        !hidden.has(upload.id) &&
                        (upload.state !== "done" || mine.current.has(upload.id)),
                )
                .map((upload) => ({
                    upload,
                    name: mine.current.get(upload.id)?.name ?? upload.path,
                    held: mine.current.has(upload.id),
                    error: faults[upload.id] || (upload.error ? why(new Error(upload.error)) : ""),
                    busy: !!busy[upload.id],
                })),
        [uploads, hidden, faults, busy],
    );

    return {
        plugin,
        status,
        user,
        place,
        opened,
        entries,
        tree,
        failure,
        strip,
        waiting,
        publishing,
        siteNote,
        publishSite,
        proceed,
        go,
        reload: () => (place ? load(place) : Promise.resolve()),
        start,
        resume,
        stop,
        drop,
        hide,
        retry: settle,
    };
};
