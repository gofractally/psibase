// What the page shows, each a LIVE QUERY of the client plugin
// (gofractally/psibase#2583): who is signed in, the status, the rows. The
// plugin answers each at once and again whenever its answer changes (the
// list is on this device, and every change of it is the plugin's own: one
// made in another tab or in the dock reaches this page with nothing asked).
// Nothing here reads with a call, listens to an event of the plugin's, or
// keeps a timer.
import type { ClientPluginState } from "@psibase/common-lib";

import { useCallback, useEffect, useRef, useState } from "react";

import { contactsQuery } from "@/generated/contacts.pql";
import { statusQuery } from "@/generated/status.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import { written } from "@/lib/live";
import { type Contact, type ContactsPlugin, ROWS, type Status } from "@/lib/plugin";

type Rows = { contacts: Contact[]; more: boolean };

const NONE: Rows = { contacts: [], more: false };

export const useContacts = (plugin: ContactsPlugin) => {
    const [state, setState] = useState<ClientPluginState>(() => plugin.state());
    const [prefix, setPrefix] = useState("");
    /** How many rows are shown: "Show more" asks the same query for more. */
    const [shown, setShown] = useState(ROWS);

    /** Signed in: the account; nobody: ""; not known yet: undefined. */
    const user = state.status === "starting" ? undefined : state.user;

    useEffect(() => {
        const stops = [
            plugin.onState(setState),
            // Another account, or the plugin was started again: the page is the new account's from its top.
            plugin.onSession((next) => {
                setState(next);
                setPrefix("");
                setShown(ROWS);
            }),
        ];
        return () => stops.forEach((stop) => stop());
    }, [plugin]);

    // (Nobody signed in: nothing is asked. Not known yet: the status is asked all the same, so that a plugin that
    // cannot be started says why.)
    const who = user === undefined ? null : user;
    const asks = user !== "";
    const status = useLiveQuery(plugin, "status", statusQuery, asks ? {} : undefined, who);
    const list = useLiveQuery(plugin, "contacts", contactsQuery, user ? { first: shown, prefix } : undefined, who);

    const read = list.data?.contacts ? { contacts: written(list.data.contacts.rows) as Contact[], more: list.data.contacts.more } : undefined;
    // (While more rows, or the rows of what was typed in "Find", are on their way, the rows shown stay.)
    const last = useRef<{ user: string | null; rows: Rows }>({ user: null, rows: NONE });
    useEffect(() => {
        if (read) last.current = { user: who, rows: read };
        // (`list.data` is another object only when an answer came.)
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [list.data, who]);
    const rows = read ?? (last.current.user === who ? last.current.rows : NONE);

    const more = useCallback(() => setShown((n) => n + ROWS), []);
    const find = useCallback((text: string) => {
        setShown(ROWS);
        setPrefix(text);
    }, []);
    const retry = useCallback(() => {
        status.retry();
        list.retry();
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [status.retry, list.retry]);

    return {
        state,
        user,
        status: status.data?.status ? (written(status.data.status) as Status) : null,
        rows,
        prefix,
        find,
        more,
        /** Why the page could not be read; null: it could. */
        failure: status.error ?? list.error ?? null,
        /** "Try again": the page's queries are opened anew. */
        retry,
    };
};
