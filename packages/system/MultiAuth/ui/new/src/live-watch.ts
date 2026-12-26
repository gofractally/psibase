// A LIVE QUERY OF AUTH-MULTI'S CLIENT PLUGIN, WATCHED (as packages/user/Profiles/ui/src/plugin-live.ts).
//
// The query was prepared when the page was built (queries/*.graphql, pql-prepared.vite.ts): at run time it is
// constant bytes handed to the client plugin's `live`, and each answer's bytes are read with the reader made for that
// query (psio's `loadPrepared`). Nothing here is compiled, and nothing is asked twice: the watch is answered now and
// again whenever the plugin says what it selects changed.
//
// The watch follows the session: it is open while somebody is signed in, and opened anew when the account changes
// or the plugin is started again (what was read is void then). CLOSED, it leaves nothing behind: the plugin's live
// query is ended and the session is no longer listened to.
//
// THE CLIENT PLUGIN IS GIVEN, not taken from the library here, because two pages use this module and each holds the
// library in its own way. "New shared account" has the library built in (plugin-live.ts gives its own
// `clientPlugin()`). The hooks of a shared account's page (account-hooks.js) run beside the account page's module,
// which takes the node's `/common/common-lib.js`, and give that library's. A page has ONE library, and so one
// connection to its host.
import type { ClientPlugin, ClientPluginState } from "@psibase/common-lib";

import { type PqlArtifact, PqlPrepared, loadPrepared } from "../../../../../../external/psio/js/src/pql-prepared";
import type { Live } from "./hooks";

/** What a watch needs of a client plugin. */
export type Watched = Pick<ClientPlugin, "live" | "onState" | "onSession">;

const UPDATED = "Shared accounts was updated. Reload this page.";

/** In the plugin's words, what a person can be told. */
const said = (message: string | undefined) =>
    message === "not-signed-in" ? "Sign in first." : message === undefined || message === "" ? "It could not be read." : message;

/**
 * The watch of the prepared query `artifact`, asked of `plugin`: `watch(pick, onItem)` hands `onItem` what `pick`
 * takes out of each answer (undefined: the answer does not have it, and the item says why in words), now and
 * whenever it changes, for as long as somebody is signed in. `onOpen` is told each time the plugin is asked anew
 * (the first time, another account, the plugin started again): what was handed over before is void then. Returns
 * the function that closes the watch.
 */
export const watching =
    <Data>(plugin: Watched, artifact: PqlArtifact) =>
    <T>(pick: (data: Data) => T | undefined, onItem: (item: Live<T>) => void, onOpen?: () => void): (() => void) => {
        const prepared = loadPrepared<Record<string, never>, Data>(artifact);
        let stop: (() => void) | undefined;
        let user: string | undefined;
        const open = () => {
            stop?.();
            onOpen?.();
            stop = plugin.live(
                prepared.request({}),
                (item) => {
                    let answer;
                    try {
                        answer = prepared.read(item.answer);
                    } catch (e) {
                        return onItem({ pending: item.pending, followed: item.followed, error: (e as Error)?.message ?? String(e) });
                    }
                    // (Whether it is followed is the plugin's to say: each item carries it.)
                    const followed = item.followed;
                    const picked = answer.data ? pick(answer.data) : undefined;
                    if (picked !== undefined) return onItem({ pending: item.pending, followed, data: picked });
                    // (A field that failed is null in the data, and its reason is the answer's first error.)
                    onItem({ pending: item.pending, followed, error: PqlPrepared.otherDefinitions(item.answer) ? UPDATED : said(answer.errors?.[0]?.message) });
                },
                (error) => onItem({ pending: false, followed: false, error: said(error ?? "It ended.") }),
            );
        };
        const follow = (state: ClientPluginState) => {
            const now = state.status === "starting" ? undefined : state.user;
            if (now === user) return;
            user = now;
            stop?.();
            stop = undefined;
            if (user) open();
        };
        const stops = [
            plugin.onState(follow),
            // The plugin was started again, or the account changed: what was read is void, and it is asked anew.
            plugin.onSession((state) => {
                user = undefined;
                follow(state);
            }),
        ];
        return () => {
            for (const end of stops) end();
            stop?.();
        };
    };
