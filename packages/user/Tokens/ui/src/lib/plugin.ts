// THE WALLET'S OWN CLIENT PLUGIN, as the pages reach it: through
// `clientPlugin()` of the library and nothing else. Under the dock the
// library carries a call to the dock's one supervisor; on the wallet's
// own host it makes the supervisor's frame itself. No page of the wallet
// reaches a supervisor any other way.
import { account, clientPlugin } from "@psibase/common-lib";

import { type Tag, tagArg } from "./addresses";
import { thisApp } from "./host";

type Plugin = ReturnType<
    typeof clientPlugin<
        Record<string, { args: object; result: unknown }>,
        Record<string, object>
    >
>;

let plugin: Plugin | undefined;

/** The one connection to the wallet's client plugin. */
export const walletPlugin = (): Plugin => (plugin ??= clientPlugin());

/** A read that is anybody's to make (a token's public details). */
export const callWallet = (method: string, args: object = {}) =>
    walletPlugin().call(method, args);

/**
 * A call made AS THE ACCOUNT THE PAGE SHOWS: a page drawn for one
 * account is never answered with another's.
 */
export const callWalletAs = (user: string, method: string, args: object = {}) =>
    account.callAs(user, thisApp(), method, args);

/** The first page of a list the plugin answers as a connection. */
export const FIRST_PAGE = { first: 100, after: null, last: null, before: null };

/**
 * A record as the plugin writes it (members in snake case) with its
 * members named as the pages' schemas name them (camel case), all the
 * way down. A connection's own members are camel case already.
 */
export const camel = (value: unknown): unknown => {
    if (Array.isArray(value)) return value.map(camel);
    if (value === null || typeof value !== "object") return value;
    // (Bytes and the like are not records.)
    if (Object.getPrototypeOf(value) !== Object.prototype) return value;
    return Object.fromEntries(
        Object.entries(value).map(([key, member]) => [
            key.replace(/_([a-z0-9])/g, (_, letter: string) => letter.toUpperCase()),
            camel(member),
        ]),
    );
};

/**
 * An address as the plugin takes one: with the member the plugin writes
 * itself (`name`, the tag as a name) present and empty, and the tag as
 * the plugin reads one (`tagArg`: exact, whatever its size).
 */
export const pluginAddress = (a: { trustee: string; beneficiary: string; kind: number; tag: Tag }) => ({
    trustee: a.trustee,
    beneficiary: a.beneficiary,
    kind: a.kind,
    tag: tagArg(a.tag),
    name: "",
});
