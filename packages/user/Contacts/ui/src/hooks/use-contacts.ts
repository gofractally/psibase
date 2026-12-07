// What the page shows, read from the plugin: who is signed in, the status
// and the rows. Read at the start, when the user types in "Find", and again
// whenever the plugin says something changed. Nothing is kept.
import type { ClientPluginState } from "@psibase/common-lib";

import { useCallback, useEffect, useRef, useState } from "react";

import {
    type Contact,
    type ContactsPlugin,
    ROWS,
    type Status,
    pageOf,
} from "@/lib/plugin";
import { why } from "@/lib/words";

type Rows = { contacts: Contact[]; more: boolean; end: string | null };

const NONE: Rows = { contacts: [], more: false, end: null };

export const useContacts = (plugin: ContactsPlugin) => {
    const [state, setState] = useState<ClientPluginState>(() => plugin.state());
    const [session, setSession] = useState(0);
    /** Counts the plugin's events: what was read before is read again. */
    const [changes, setChanges] = useState(0);
    const [status, setStatus] = useState<Status | null>(null);
    const [rows, setRows] = useState<Rows>(NONE);
    const [prefix, setPrefix] = useState("");
    const [failure, setFailure] = useState<string | null>(null);
    /** The latest reading: an answer to an earlier one is dropped. */
    const reading = useRef(0);
    const shown = useRef(0);

    /** Signed in: the account; nobody: ""; not known yet: undefined. */
    const user = state.status === "starting" ? undefined : state.user;

    const read = useCallback(
        (page: ReturnType<typeof pageOf>, find: string) =>
            find
                ? plugin.call("find", { prefix: find, page })
                : plugin.call("contacts", { page }),
        [plugin],
    );

    useEffect(() => {
        const changed = () => setChanges((n) => n + 1);
        const stops = [
            plugin.on("contacts_changed", changed),
            plugin.on("requests_changed", changed),
            plugin.on("permission_changed", changed),
            plugin.onState(setState),
            // Another account, or the plugin was started again: everything read is void.
            plugin.onSession(() => {
                setStatus(null);
                setRows(NONE);
                setPrefix("");
                shown.current = 0;
                setSession((n) => n + 1);
            }),
        ];
        return () => stops.forEach((stop) => stop());
    }, [plugin]);

    useEffect(() => {
        if (!user) return;
        const mine = ++reading.current;
        void (async () => {
            try {
                const [status, got] = await Promise.all([
                    plugin.call("status", {}),
                    // As many rows as are shown, from the top.
                    read(pageOf(Math.max(ROWS, shown.current)), prefix),
                ]);
                if (mine !== reading.current) return;
                shown.current = got.edges.length;
                setStatus(status);
                setRows({
                    contacts: got.edges.map((edge) => edge.node),
                    more: got.pageInfo.hasNextPage,
                    end: got.pageInfo.endCursor ?? got.edges.at(-1)?.cursor ?? null,
                });
                setFailure(null);
            } catch (error) {
                if (mine === reading.current) setFailure(why(error));
            }
        })();
    }, [plugin, read, user, session, changes, prefix]);

    /** "Show more": the page after the last row. */
    const more = useCallback(async () => {
        const mine = ++reading.current;
        try {
            const got = await read(pageOf(ROWS, rows.end), prefix);
            if (mine !== reading.current) return;
            shown.current += got.edges.length;
            setRows((before) => ({
                contacts: [...before.contacts, ...got.edges.map((edge) => edge.node)],
                more: got.pageInfo.hasNextPage,
                end: got.pageInfo.endCursor ?? got.edges.at(-1)?.cursor ?? before.end,
            }));
        } catch (error) {
            if (mine === reading.current) setFailure(why(error));
        }
    }, [read, rows.end, prefix]);

    const find = useCallback((text: string) => {
        shown.current = 0;
        setPrefix(text);
    }, []);

    return { state, user, status, rows, prefix, find, more, failure, changes };
};
