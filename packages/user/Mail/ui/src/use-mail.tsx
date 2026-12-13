// What every part of the page shares: the plugin, who is signed in, the folders, and "something changed".
import { createContext, useContext } from "react";

import type { Route } from "@/lib/route";
import type { Folder, MailPlugin, Settings, Status } from "@/plugin";

export type Mail = {
    plugin: MailPlugin;
    user: string;
    status: Status;
    folders: Folder[];
    settings: Settings;
    /** Counts up whenever the plugin says the mail changed: what was read is read again. */
    version: number;
    route: Route;
    go: (to: Route, replace?: boolean) => void;
    /** One line said to the person for a few seconds. */
    say: (words: string) => void;
    /** Does it, and says why if the plugin refuses. */
    run: (work: Promise<unknown>, done?: string) => Promise<boolean>;
    /** This page is the top of its tab (not in the app's frame). */
    ownTab: boolean;
    /** Goes to Files, where the person changes what ChainMail may keep there ("Apps"). */
    openFiles: () => void;
};

export const MailContext = createContext<Mail | null>(null);

export const useMail = (): Mail => {
    const mail = useContext(MailContext);
    if (!mail) throw new Error("outside the page");
    return mail;
};
