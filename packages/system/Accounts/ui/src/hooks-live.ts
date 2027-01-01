// THE LIVE HOOKS: the contract of hooks.ts answered by the accounts
// service's client plugin (packages/system/Accounts/client-plugin, served as
// /client/client-plugin.wasm), through common-lib's `clientPlugin`, as
// packages/user/Profiles/ui does. The page makes no request of its own.
//
// WHAT IS WATCHED is the plugin's live queries (plugin-live.ts); WHAT THE
// PERSON DOES is a call of the plugin. No call reads, and no event of the
// plugin is listened for: what changed comes as the next answer of a watch.
//
//   watchRequests   the plugin's query `requests`: the person's own rows on this device, held by the plugin
//                   and said anew as it writes them. Followed.
//   watchTrusted    the plugin's query `trusted`: the same.
//   watchPageRequests, watchTrustedPages
//                   the plugin's queries `pageRequests` and `trustedPages`: the same two about an account's pages
//                   (rows of their own in the plugin).
//   watchProfile    NOT A QUERY: the account's name, and that the person is signed in as it, which is the
//                   session's word (the host's, through the plugin's state). The accounts service keeps, of an
//                   account, its auth service and two counters and nothing the Profile tab shows; and it says no
//                   UI event, so nothing of it could be kept current (ui/SPEC.md has what each part needs).
//   watchSlots      NOT THIS PLUGIN'S: who owns and who manages an account is its auth service's to say. One
//                   answer, null: the page has no Security tab.
//   watchServices   NOT THIS PLUGIN'S: whether an account runs a service is `setcode`'s to say. One answer,
//                   "cannot be said": the page says where its program is replaced.
//   watchRequest    the plugin's queries `request(id)` and `pageRequest(id)`, asked as one: the one request the
//                   approval page (approve.html) is for. Followed.
//
// THE NODE'S LIBRARY IS THIS FILE'S FIRST IMPORT, AND A PAGE'S ENTRY IMPORTS THIS FILE FIRST: as the library is
// read in a frame it says the page's hello to Home (the word of the load, and the path the document loaded with),
// and Home draws a framed page only once that hello has come (within 4 s of making the frame, or its window says
// the page "could not show its question here"). Nothing of the page's own goes before it.
import { type ClientPluginState, account, dock, onlyInHome, ownsTab, siblingUrl } from "@psibase/common-lib";

import type { AccountsHooks, Live, Session } from "./hooks";
import { plugin, watchPageRequests, watchRequest, watchRequests, watchTrusted, watchTrustedPages } from "./plugin-live";

/** Whether the tab is on its way to Home: asked once, as the page starts. */
let leaving: boolean | undefined;

const sessionOf = (state: ClientPluginState): Session => ({
    ready: state.status !== "starting",
    user: state.user,
    notice:
        state.status === "stale"
            ? `What is shown may be behind: ${state.reason || "the connection is being made again"}.`
            : state.status === "not live"
              ? state.reason
                  ? `What is shown is not being kept current (${state.reason}).`
                  : "What is shown is not being kept current."
              : "",
});

/** Never reached: the page offers only what a watch said, and nothing of these is said here. */
const unsupported = async (): Promise<never> => {
    throw new Error("This cannot be done here yet.");
};

/** One answer that nothing here changes: said once, when the watch is opened. Nothing is followed, and nothing is missed. */
const once =
    <T>(data: T) =>
    (onItem: (item: Live<T>) => void) => {
        onItem({ pending: false, followed: true, data });
        return () => undefined;
    };

export const hooks: AccountsHooks = {
    session: () => sessionOf(plugin().state()),
    onSession: (handler) => plugin().onState((state) => handler(sessionOf(state))),
    // (The network's name is the node's own, said by the node's library: it is no state of a service.)
    network: async () => (await plugin().networkName()).name,

    now: () => Math.floor(Date.now() / 1000),

    // WHAT CAN BE SAID OF AN ACCOUNT TODAY IS ITS NAME, and that the person is signed in as it: the session's
    // word, said anew whenever the session changes (the page opens its watches anew then). Its name and words
    // (profiles), who or what holds it (the auth service) and the service it runs (setcode, the App Store) are
    // other apps' to say, and a page talks only to its own app's plugin. Until this plugin has them, nothing of
    // them is here, and the page shows nothing of them: no Security tab, no listing. (Each is listed, with what
    // it needs, in ui/SPEC.md.)
    watchProfile: (name, onItem) => {
        const say = (state: ClientPluginState) => onItem({ pending: false, followed: true, data: { account: name, ...(name === state.user ? { access: "self" as const } : {}) } });
        return plugin().onState(say);
    },
    watchSlots: (_account, onItem) => once(null)(onItem),
    // NOT KNOWN TODAY: whether an account runs a service is the `setcode` service's to say, and accounts' plugin
    // has no query of it (a plugin asks its own service only). The page then says where its program is replaced:
    // in the terminal, whose view (../../cli-view) is given the host's file chooser (ui/SPEC.md, `services.replace`).
    watchServices: (_account, onItem) => once({ known: false as const })(onItem),
    // (Never opened: the page offers a change of owner or manager only where `watchSlots` said who they are.)
    watchAuthServices: (_account, onItem) => once([])(onItem),
    watchPerson: (_name, onItem) => once(null)(onItem),
    saveAbout: unsupported,
    changeSlot: unsupported,

    watchRequests,
    watchTrusted,
    watchPageRequests,
    watchTrustedPages,
    watchRequest,
    answerRequest: async (id, allow, always) => void (await plugin().call("answer_request", { id, allow, always })),
    distrust: async (name, app) => void (await plugin().call("distrust", { account: name, app })),
    distrustEntry: async (name, app, kind) => void (await plugin().call("distrust_entry", { account: name, app, kind })),

    onPresent: (handler) => plugin().onPresent((asked) => asked.route === "request" && handler(asked.request)),

    // IN HOME (common-lib `dock`, `onlyInHome`): at its own address the tab is handed to Home; in Home's frame who is
    // signed in is Home's word (the plugin's state says it), a sign-in is asked of Home, and Home names the place.
    home: {
        addressing: "path",
        leaving: () => (leaving ??= onlyInHome()),
        inside: () => dock.framed,
        askSignIn: () => dock.round("sign-in"),
        onPlace: (handler) => {
            dock.onRoute(handler);
            return () => dock.onRoute(() => undefined);
        },
    },

    // (Nothing is known of an account's service here, so the App Store is not offered for it.)
    links: { signIn: () => account.links.signIn(), listInStore: () => "" },

    // THE APPROVAL PAGE ON A PAGE OF ITS OWN. Whether it is the top of its tab is the browser's word (`ownsTab`).
    // A sign-in and a choice of account are the library's own rounds, made in the person's press: they go to the
    // sign-in page and come back to this same address. Another app's site is the library's address of it
    // (`siblingUrl`: this network, that app's account, its first page).
    own: {
        tab: () => ownsTab(),
        signIn: () => void account.signIn(),
        chooseAccount: () => void account.switchTo(),
        siteOf: (app) => siblingUrl(null, app, "/"),
    },
};
