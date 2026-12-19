// What the page shows: who is signed in, and THE LIST AS ITS WATCH IS ANSWERED. The first rows of the list are
// watched (lib/plugin.ts `watchRows`), now and again whenever the plugin says what they are changed: by what the
// person did here, by another view, or by what Profiles says of an account. Nothing is read, and nothing is asked
// again because something changed; the watch is opened anew only when WHAT IS WATCHED is another ("Show more", what
// is typed in "Find").
import type { ClientPluginState } from "@psibase/common-lib";

import { useCallback, useEffect, useState } from "react";

import { type Contact, type ContactsPlugin, ROWS, type Status, watchRows } from "@/lib/plugin";

type Rows = { contacts: Contact[]; more: boolean };

const NONE: Rows = { contacts: [], more: false };

export const useContacts = (plugin: ContactsPlugin) => {
    const [state, setState] = useState<ClientPluginState>(() => plugin.state());
    const [prefix, setPrefix] = useState("");
    /** How many rows are to be shown. */
    const [shown, setShown] = useState(ROWS);
    /** What the watch said last: it stays while another has not said yet, and when one could not be read. */
    const [drawn, setDrawn] = useState<{ status: Status; rows: Rows } | null>(null);
    const [failure, setFailure] = useState<string | null>(null);
    /** Changes made elsewhere do not arrive by themselves now. */
    const [notLive, setNotLive] = useState(false);

    /** Signed in: the account; nobody: ""; not known yet: undefined. */
    const user = state.status === "starting" ? undefined : state.user;

    useEffect(() => {
        const stops = [
            plugin.onState(setState),
            // Another account, or the plugin was started again: everything shown is void.
            plugin.onSession(() => {
                setDrawn(null);
                setFailure(null);
                setPrefix("");
                setShown(ROWS);
            }),
        ];
        return () => stops.forEach((stop) => stop());
    }, [plugin]);

    useEffect(
        () =>
            watchRows(plugin, shown, prefix.trim() ? prefix : null, (item) => {
                setNotLive(!item.followed);
                if (item.data === undefined) return setFailure(item.error ?? null);
                setFailure(null);
                setDrawn({ status: item.data.status, rows: { contacts: item.data.contacts, more: item.data.contacts.length < item.data.total } });
            }),
        [plugin, shown, prefix],
    );

    /** "Show more": `ROWS` more rows are watched. */
    const more = useCallback(() => setShown((n) => n + ROWS), []);

    const find = useCallback((text: string) => {
        setShown(ROWS);
        setPrefix(text);
    }, []);

    return {
        state,
        user,
        status: user ? (drawn?.status ?? null) : null,
        rows: user ? (drawn?.rows ?? NONE) : NONE,
        prefix,
        find,
        more,
        failure,
        notLive: !!user && notLive,
    };
};
