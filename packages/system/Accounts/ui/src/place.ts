// WHERE THE PAGE IS, AS ITS ADDRESS SAYS IT: an account and a tab.
//
// BY ITS PATH (the page a network serves): `/<account>/<tab>`. Home shows the page at
// `home.<network>/@accounts/<account>/<tab>`, and what follows `@accounts` is this path. `/<tab>` and `/` are the
// signed-in account's.
// BY WHAT FOLLOWS `#` (the mock, one file opened from disk, which has no paths of its own): `#<account>/<tab>`,
// `#<tab>`.
// Which of the two a build has is its hooks' word (`home.addressing`); nothing here asks.
import type { Addressing } from "./hooks";
import { TABS, type Tab, byFragment, cleanName } from "./page";

/** An account ("": the signed-in one) and a tab. */
export type Named = { account: string; tab: Tab };

const isTab = (name: string | undefined): name is Tab => TABS.includes(name as Tab);

/** The account and the tab that `/`-separated names say: `a/tab`, `tab`, `a` (its first tab), or nothing. */
const named = (names: string[]): Named => {
    const last = names[names.length - 1];
    if (names.length >= 2) return { account: cleanName(names[0]), tab: isTab(last) ? last : "profile" };
    return isTab(last) ? { account: "", tab: last } : { account: cleanName(last ?? ""), tab: "profile" };
};

/** What an address names. */
export const placeNamed = (at: { pathname: string; hash: string }, addressing: Addressing): Named =>
    named((addressing === "path" ? at.pathname : at.hash.slice(1)).split("/").filter((name) => name !== ""));

/** What a path names (one Home handed over: path, query and fragment as one text). */
export const placeOfPath = (path: string): Named => placeNamed({ pathname: path.replace(/[?#].*$/s, ""), hash: "" }, "path");

/**
 * The address of a place, as the page writes it for itself. `account`: the one shown; `own`: it is the signed-in
 * one. By path the account is always named (the address is then the same for whoever opens it); by fragment the
 * signed-in account is left out.
 */
export const placeAddress = (addressing: Addressing, place: { account: string; own: boolean; tab: Tab }): string =>
    addressing === "path" ? `/${place.account ? `${place.account}/` : ""}${place.tab}` : byFragment(place);

/** The event that says the address changed under the page (Back, Forward, a link to a place of it). */
export const placeEvent = (addressing: Addressing): "popstate" | "hashchange" => (addressing === "path" ? "popstate" : "hashchange");
