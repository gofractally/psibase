// The "Apps" list's state: what the client plugin answered last of the
// apps that keep files for the user, read again when the plugin says a
// grant or an app's folder changed (`apps_changed`) and after each action.
// Subscribe first, then read.
import { useCallback, useEffect, useRef, useState } from "react";

import { appFolders, endApp, setQuota } from "@/lib/apps";
import type { AppFolder, FilesPlugin } from "@/lib/plugin";
import { num, why } from "@/lib/words";

export type Apps = ReturnType<typeof useApps>;

/** `user`: who is signed in; "" or none: nobody, and nothing is asked. */
export const useApps = (plugin: FilesPlugin, user: string | undefined) => {
    /** None: not read yet. */
    const [folders, setFolders] = useState<AppFolder[] | null>(null);
    /** Why the list could not be read. */
    const [failure, setFailure] = useState<string | null>(null);
    /** Why the last action on an app failed, by app. */
    const [faults, setFaults] = useState<Record<string, string>>({});
    const [busy, setBusy] = useState<Record<string, boolean>>({});
    /** The quota each app had when it was last seen allowed: what "Allow again" gives back. */
    const before = useRef<Record<string, number>>({});
    const reading = useRef(0);

    const reload = useCallback(async () => {
        if (!user) return;
        const mine = ++reading.current;
        try {
            const got = await appFolders(plugin);
            if (mine !== reading.current) return;
            for (const folder of got)
                if (folder.granted && num(folder.quota) > 0) before.current[folder.app] = num(folder.quota);
            setFolders(got);
            setFailure(null);
        } catch (error) {
            if (mine === reading.current) setFailure(why(error));
        }
    }, [plugin, user]);

    useEffect(() => {
        reading.current++;
        before.current = {};
        setFolders(null);
        setFailure(null);
        setFaults({});
        setBusy({});
        if (!user) return;
        const off = plugin.on("apps_changed", () => void reload());
        void reload();
        return off;
    }, [plugin, user, reload]);

    /** One action on an app: why it failed is kept for its row, and the list is read again either way. */
    const act = useCallback(
        async (app: string, run: () => Promise<unknown>): Promise<boolean> => {
            setBusy((was) => ({ ...was, [app]: true }));
            setFaults((was) => {
                const next = { ...was };
                delete next[app];
                return next;
            });
            let ok = true;
            try {
                await run();
            } catch (error) {
                ok = false;
                setFaults((was) => ({ ...was, [app]: why(error) }));
            }
            setBusy((was) => ({ ...was, [app]: false }));
            await reload();
            return ok;
        },
        [reload],
    );

    return {
        folders,
        failure,
        faults,
        busy,
        reload,
        /** The quota `app` had when this page last saw it allowed. */
        quotaBefore: (app: string): number | undefined => before.current[app],
        setQuota: (app: string, quota: number) => act(app, () => setQuota(plugin, app, quota)),
        end: (app: string, remove: boolean) => act(app, () => endApp(plugin, app, remove)),
    };
};
