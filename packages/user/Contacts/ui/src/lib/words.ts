// The page's own words: how a count, a day and the answer of an import are
// said. What went wrong with what the user typed is NOT here: those
// sentences are the plugin's (`Outcome.text`), shown as they are.
import type { Contact, Imported } from "@/lib/plugin";

/** "3 contacts · kept on this device only" */
export const countLine = (contacts: number): string =>
    `${contacts} ${contacts === 1 ? "contact" : "contacts"} · kept on this device only`;

/** The first line of a row: the nickname, or the account where there is none. */
export const nameShown = (contact: Pick<Contact, "account" | "nickname">) =>
    contact.nickname || contact.account;

/** "4 December 2026", of seconds since 1970. */
export const dayOf = (seconds: number | string): string =>
    new Date(Number(seconds) * 1000).toLocaleDateString("en-GB", {
        day: "numeric",
        month: "long",
        year: "numeric",
    });

/** "12 added, 3 you already had, 2 left out." */
export const broughtIn = (result: Imported): string => {
    const said = [`${result.added} added`];
    if (result.changed > 0) said.push(`${result.changed} changed`);
    if (result.kept > 0) said.push(`${result.kept} you already had`);
    if (result.skipped.length > 0) said.push(`${result.skipped.length} left out`);
    return `${said.join(", ")}.`;
};

/** The profiles app's site on this network, and a path of it. */
export const profilesUrl = (
    location: { protocol: string; host: string },
    path = "/",
): string => {
    const network = location.host.split(".").slice(1).join(".");
    return `${location.protocol}//profiles.${network}${path}`;
};

/** A call that gave no answer, in the words it came with. */
export const why = (error: unknown): string => {
    const text = ((error as { message?: string })?.message ?? String(error)).trim();
    return /[.!?]$/.test(text) ? text : `${text}.`;
};
