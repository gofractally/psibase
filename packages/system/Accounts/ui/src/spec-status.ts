// THE BUILD STATUS OF THE ACCOUNTS PAGE: one table, item by item.
//
// The mock is the design, complete. This table says, for every item on its
// three tabs and for every hook of the contract (hooks.ts), what stands
// between the design and the live page:
//   a  works today: the accounts client plugin answers it
//   b  needs a call in a client plugin, or a page or site setting, of an app that exists (which, and what)
//   c  needs chain support: the services keep no such thing today
//   h  needs host support: Home's frame, the supervisor or the terminal's host does not offer it yet
// with the evidence: a file of this repository and the names of the things in it.
//
// A row with `under` is a REQUIREMENT of the item it names (the panel's
// frame has its nine, and what the Keys panel inside it must show): the mock draws no thing of its own for it; "Build
// status" lists it at that item, and "What to build" and SPEC.md list it
// like any other row.
//
// It is read by the MOCK only (hooks-mock.ts: the "Build status" markers and
// the "What to build" view) and written out as ../SPEC.md by
// scripts/write-spec.mjs, which `yarn mock` runs: the two cannot differ (a
// test holds SPEC.md to this file). The page (page.ts) does not read it: it
// only names its items (`data-spec`), and the live page is what the live
// hooks answer. Implementation words belong here; they are for the builder.
//
// No test holds the evidence to the files it cites. `node --no-warnings
// scripts/write-spec.mjs --check` writes nothing and says where a cited file
// or name is not in the tree: whoever changes this table runs it.
//
// (This file is also run by node as it is, to write SPEC.md: types only,
// nothing a type stripper cannot erase.)
import type { AccountsHooks } from "./hooks";

export type Hook = keyof AccountsHooks;
export type StatusClass = "a" | "b" | "c" | "h";
/** One piece of evidence: a file, the things in it that the row leans on, and what they show. */
export type Cite = {
    /** From the repository's root: a file, or a folder. Empty: the entry is a sentence and cites nothing. */
    file: string;
    /**
     * The things in the file (a function, a field, a constant, an action, a heading), each written as the file writes
     * it, so that a search of the file finds it. None: the entry cites the file alone (it speaks of the whole file, or
     * says that something is absent from it).
     */
    names: string[];
    /** What they show. */
    says: string;
};
export type SpecRow = {
    /** The item's name on the page (`data-spec`). */
    id: string;
    screen: "Page" | "Profile" | "Security" | "Services";
    /** What the person sees or does. */
    item: string;
    class: StatusClass;
    /** a: "". b: the app(s) whose plugin, page or site setting needs the change. c: what the chain lacks, in a few words. h: what the host lacks. */
    where: string;
    /** What is to be built, for the builder. */
    needs: string;
    /** The hooks of the contract this item is answered by. */
    hooks: Hook[];
    /** Each a file and the names in it. Never a line number: every change of the file moves its lines. */
    evidence: Cite[];
    /** The item this row is a requirement of; absent: it is an item the page draws. */
    under?: string;
};

/** A file, the names in it, and what they show. */
const at = (file: string, names: string[] = [], says = ""): Cite => ({ file, names, says });
/** A sentence that cites no file. */
const said = (says: string): Cite => ({ file: "", names: [], says });
/** An evidence entry as it is written out (SPEC.md, the mock): the file, its names in code type, the words in brackets. */
export const citeWords = ({ file, names, says }: Cite): string => [file, names.map((name) => `\`${name}\``).join(", "), file && says ? `(${says})` : says].filter(Boolean).join(" ");

const ACCOUNTS_API = "packages/system/Accounts/client-plugin/api/src/lib.rs";
const ACCOUNTS_HPP = "packages/system/Accounts/include/services/system/Accounts.hpp";
const RACCOUNTS = at("packages/system/Accounts/src/RAccounts.cpp", ["auto getAccount", "auto getAccounts", "struct AccountView"], "each row has authService");
const AUTHSIG_API = "packages/system/AuthSig/client-plugin/api/src/lib.rs";
const AUTHSIG_HPP = "packages/system/AuthSig/include/services/system/AuthSig.hpp";
const MULTI_QUERY = "packages/system/MultiAuth/query-service/src/lib.rs";
const DELG_QUERY = "packages/system/AuthDelegate/src/RAuthDelegate.cpp";
const SETCODE_QUERY = "packages/system/SetCode/src/RSetCode.cpp";
const VERIFIER_RS = "rust/psibase/src/verifier.rs";
const PROFILES_API = "packages/user/Profiles/client-plugin/api/src/lib.rs";
const ROLES_API = "packages/system/Roles/client-plugin/api/src/lib.rs";
const STORE_QUERY = "packages/user/AppStore/query-service/src/lib.rs";
const PACKAGES_HPP = at("packages/user/Packages/include/services/user/Packages.hpp", ["struct InstalledPackage"], "name, version, description, accounts, services, owner");
const HOME_MAIN = "packages/user/Home/ui/src/main.ts";
const DOCK = "packages/user/CommonApi/common/packages/common-lib/src/dock.ts";
const LIVE = "packages/system/Accounts/ui/src/hooks-live.ts";
const PAGE = "packages/system/Accounts/ui/src/page.ts";
/** A page talks only to its own app's plugin: so each read of another app is a call the accounts plugin makes. */
const ONLY_OWN = at("doc/src/specifications/app-architecture/client-plugins.md", ["A view talks only to its own app's client plugin."]);
const ONE_SLOT = at(ACCOUNTS_HPP, ["struct Account", "PSIO_REFLECT(Account, accountNum, authService, authSequence, txSequence, fullName)"], "the account row: ONE auth service, no owner, no manager");
const SLOTS = "an owner slot and a manager slot on the account";
const SLOTS_NEEDS =
    "accounts service: two slots on the account row in place of the one `authService`, each naming an account or an auth service (owner: the last word, and the only one that sets either slot; manager: everything else), `setOwner` and `setManager` authorized by the owner, and both in `getAccount`. Transact asks the manager's auth for an account's actions and the owner's for these two. This changes a declared row and action of a system service: ask before a chain is meant to live.";
const AUTH_CSP = ["packages/system/AuthSig/ui/site/_csp", "packages/system/MultiAuth/ui/site/_csp"].map((file) => at(file, ["frame-ancestors 'self' home.{{root}}"], "for the whole site"));

export const SPEC: SpecRow[] = [
    // ------------------------------------------------------------------ Page
    {
        id: "page.session",
        screen: "Page",
        item: "Who is signed in, the network's name, Sign in, the time",
        class: "a",
        where: "",
        needs: "",
        hooks: ["session", "onSession", "network", "links", "now", "home"],
        evidence: [at(LIVE, ["clientPlugin", "networkName", "onlyInHome"], "common-lib's clientPlugin: state, onState, networkName; in Home: common-lib's dock and onlyInHome")],
    },
    {
        id: "page.viewing",
        screen: "Page",
        item: "Showing another account you may act as, and Back to your own",
        class: "c",
        where: SLOTS,
        needs: "Follows 'Accounts this account owns or manages' (profile.related): the page itself is done.",
        hooks: [],
        evidence: [ONE_SLOT],
    },
    // --------------------------------------------------------------- Profile
    {
        id: "profile.name",
        screen: "Profile",
        item: "The account's name and initial",
        class: "a",
        where: "",
        needs: "",
        hooks: ["watchProfile"],
        evidence: [at(LIVE, ["watchProfile"], "the name asked for")],
    },
    {
        id: "profile.access.self",
        screen: "Profile",
        item: "\"Signed in\"",
        class: "a",
        where: "",
        needs: "",
        hooks: ["watchProfile"],
        evidence: [at(LIVE, ["watchProfile", "access: \"self\" as const"], "access is 'self' where the name is the session's")],
    },
    {
        id: "profile.access.other",
        screen: "Profile",
        item: "\"Your passkey\" / \"Owner · Manager\" / \"Owner\" / \"Manager\" / \"One of its owners\" / \"One of its managers\" / \"View only\"",
        class: "c",
        where: SLOTS,
        needs: "The two slots and a query of them. Until then only what the roles registry knows can be said: accounts plugin -> roles `roles_of` (class b).",
        hooks: ["watchProfile"],
        evidence: [ONE_SLOT, at(ROLES_API, ["fn roles_of"], "the accounts a person may act as")],
    },
    {
        id: "profile.about",
        screen: "Profile",
        item: "Display name, short bio, picture",
        class: "b",
        where: "accounts (asking profiles)",
        needs: "accounts plugin: a read that asks the profiles plugin `profile(account)`.",
        hooks: ["watchProfile"],
        evidence: [at(PROFILES_API, ["fn profile", "pub struct Profile"], "Profile: display_name, bio, avatar"), ONLY_OWN],
    },
    {
        id: "profile.about.edit",
        screen: "Profile",
        item: "Edit the name and the words in place; Save",
        class: "b",
        where: "accounts (asking profiles)",
        needs: "accounts plugin: a write that hands its transaction to the profiles plugin `save` (and `set_picture` for the picture).",
        hooks: ["saveAbout"],
        evidence: [at(PROFILES_API, ["fn save", "fn set_picture"])],
    },
    {
        id: "profile.created",
        screen: "Profile",
        item: "Created on (date), and by whom",
        class: "c",
        where: "created date and creator of an account",
        needs: "accounts service: keep the time an account was created and its creator, and answer them in a query.",
        hooks: ["watchProfile"],
        evidence: [ONE_SLOT],
    },
    {
        id: "profile.invited",
        screen: "Profile",
        item: "Invited by",
        class: "c",
        where: "inviter of an account, readable by others",
        needs: "invite service: a query of the inviter by account. Today `consumed(inviteId, inviter, account)` is told to the inviter's own session only.",
        hooks: ["watchProfile"],
        evidence: [at("packages/user/Invite/include/services/user/Invite.hpp", ["void consumed"], "to the inviter's session and nobody else"), at("packages/user/Invite/client-plugin/api/src/lib.rs", ["fn made_me"], "only about the signed-in account, for an id it knows")],
    },
    {
        id: "profile.kind",
        screen: "Profile",
        item: "A person's account, or one that runs a service (opens the Services tab)",
        class: "b",
        where: "accounts (asking setcode)",
        needs: "accounts plugin: a read of setcode's query `code(account)` (accounts is setcode's front). The same call as services.status.",
        hooks: ["watchProfile"],
        evidence: [at(SETCODE_QUERY, ["auto code(AccountNumber account)"]), at(LIVE, ["watchServices", "known: false"], "services: not known today")],
    },
    {
        id: "profile.related",
        screen: "Profile",
        item: "Accounts this account owns or manages, each opening its page",
        class: "c",
        where: `${SLOTS}, looked up from the holder's side`,
        needs: "The two slots, and a query by owner and by manager. The nearest today: auth-delg `owned(account)` (accounts whose one auth service is auth-delg with this owner), auth-dyn `get_managed(manager)`, roles `roles_of`.",
        hooks: ["watchProfile"],
        evidence: [ONE_SLOT, at(DELG_QUERY, ["auto owned"]), at("packages/system/AuthDyn/query-service/src/lib.rs", ["fn get_management", "fn get_managed"]), at(ROLES_API, ["fn roles_of"])],
    },
    // -------------------------------------------------------------- Security
    {
        id: "owner.card",
        screen: "Security",
        item: "Owner card: who or what holds the owner slot; a section that opens and closes by its whole header, which says the holder (icon, name, the one line) while it is closed",
        class: "c",
        where: SLOTS,
        needs: `${SLOTS_NEEDS} What can be shown before that (class b): ONE card for the account's one auth service, from the accounts plugin reading its own service's \`getAccount(account).authService\`.`,
        hooks: ["watchSlots"],
        evidence: [ONE_SLOT, at(ACCOUNTS_HPP, ["setAuthServ"], "the account sets its own one auth service"), RACCOUNTS, at(ACCOUNTS_API, [], "the plugin's calls: none reads the accounts service")],
    },
    {
        id: "manager.card",
        screen: "Security",
        item: "Manager card: who or what holds the manager slot, always shown as its own holder (never \"the same as the owner\"); a section that opens and closes like the owner's",
        class: "c",
        where: SLOTS,
        needs: "As owner.card. For an account that signs with keys the two sides exist today INSIDE auth-sig: its record has an owner key and an active key, and the Manager card's frame shows the active key (keys.list). auth-dyn keeps a `manager` per account.",
        hooks: ["watchSlots"],
        evidence: [ONE_SLOT, at(AUTHSIG_HPP, ["struct AuthRecord", "AuthKey owner", "AuthKey active"]), at("packages/system/AuthDyn/service/src/lib.rs", ["pub struct Management", "pub manager: AccountNumber"])],
    },
    {
        id: "slot.person",
        screen: "Security",
        item: "The holder is an individual account: the person's card (picture, name, account name)",
        class: "c",
        where: SLOTS,
        needs: "A slot that names an account. Today an account is another's only through auth-delg (the account's one auth service is auth-delg, whose `owner(account)` names the owner): with the slots, auth-delg is the 1:1 case and is not needed for it. The card's picture and name: accounts plugin asking profiles `profile(account)` (class b).",
        hooks: ["watchSlots"],
        evidence: [ONE_SLOT, at(DELG_QUERY, ["auto owner"]), at(PROFILES_API, ["fn profile"])],
    },
    {
        id: "slot.service",
        screen: "Security",
        item: "The holder is an auth service: its card (icon, name, who publishes it). The signature service is \"Keys\", with a key icon",
        class: "b",
        where: "accounts (asking appstore)",
        needs: "accounts plugin: a read that asks the App Store's `app(account)` for the auth service's listing: `card.name`, `card.icon`, `developer_name` (`card.line` is shown only in the list a person chooses from). The name is the service's own to set in its listing: the mock uses \"Keys\" for auth-sig. auth-multi and union-vote list themselves today (\"Shared accounts\", \"Union Vote\"): auth-sig, auth-delg, auth-any and auth-dyn need a listing (`appstore.listIfReady` in their postinstall, with `profile.json` and an icon in the site), or the card says \"Not listed in the App Store\" and shows the account's name. Which slot the card is in is class c (owner.card).",
        hooks: ["watchSlots"],
        evidence: [
            at(STORE_QUERY, ["fn app", "struct AppPage", "struct Card"], "app(account) -> AppPage; Card: name, line, icon, control"),
            at("packages/system/MultiAuth/service/Cargo.toml", ["listIfReady", "name = \"Shared accounts\""], "auth-multi lists itself: name, line, category"),
            at("packages/user/UnionVote/service/Cargo.toml", ["listIfReady", "name = \"Union Vote\""], "union-vote lists itself: name, line, category"),
            at("CMakeLists.txt", ["NAME AuthSig", "No store listing", "NAME AuthDelegate", "NAME AuthAny"], "the other auth services: a package DESCRIPTION only, no icon, no publisher"),
            ONLY_OWN,
        ],
    },
    {
        id: "slot.summary",
        screen: "Security",
        item: "The one line the auth service reports of this account (\"Passkey\", \"3 people, any 2\")",
        class: "c",
        where: "a summary line that an auth service answers for an account",
        needs: "One query every auth service answers, `summary(account) -> String` (a person's words, made by the service: Accounts shows it as it is and reads nothing else). None has it: `roles::RoleInfo` says only public / waiting / ready. The parts exist per service (auth-sig `account(name)`: keys and partner; auth-multi `record(account)`: members and approvalsNeeded, hidden from non-members unless public; auth-delg `owner(account)`), but Accounts must not know each service's records.",
        hooks: ["watchSlots"],
        evidence: [at("packages/system/Roles/service/src/lib.rs", ["pub struct RoleInfo"], "public, waiting, ready"), at("packages/system/AuthSig/src/RAuthSig.cpp", ["auto account(AccountNumber name)"]), at(MULTI_QUERY, ["fn record"]), at(DELG_QUERY, ["auto owner"])],
    },
    {
        id: "slot.panel",
        screen: "Security",
        item: "The auth service's own control panel for this slot of this account, in a frame like a small window: its title bar has the service's icon and name and nothing else; it is shown when the card is open",
        class: "h",
        where: "a page inside an app's frame is not answered by Home",
        needs: "The frame itself is in the page (sandboxed, sized by one number). Showing a real panel in it needs the panel.* rows under this one; what the panel of each service shows is the keys.* and shared.* rows (the mock's sample panels: src/panels-mock.ts). No auth service has a page meant for it today: auth-sig's page is about the signed-in user only (its People and Waiting tabs show sample data), auth-multi's takes the account in its hash, auth-delg's is about the account in use there, union-vote's takes the account in its address; auth-any, auth-none and auth-dyn have no page.",
        hooks: ["watchSlots"],
        evidence: [
            at(PAGE, ["drawPanel"], "sandbox, allow, the height"),
            at("packages/system/AuthSig/ui/site/page-config.js", ["shared: false"]),
            at("packages/system/AuthSig/ui/site/hooks.js", ["export const SAMPLE = true"], "sample data"),
            at("packages/system/MultiAuth/ui/site/page-config.js", ["#/<account>/people"]),
            at("packages/system/AuthDelegate/ui/index.html", ["The page of the account in use at auth-delg"]),
            at("packages/user/UnionVote/site/index.html", ["/?union=<account>"]),
        ],
    },
    {
        id: "panel.address",
        under: "slot.panel",
        screen: "Security",
        item: "Panel requirement 1: the panel's address is never taken from chain data or from the address bar",
        class: "b",
        where: "auth-sig and auth-multi (a page each), and accounts",
        needs: "The address is made by the accounts plugin and by nothing else: `https://<auth service's account>.<root>/panel.html?account=<account>&slot=owner|manager`, the service's account being the one read from the account row, the path fixed. An auth service says it has a panel by HAVING that file: Accounts frames the path and shows the panel only once it has said its height within a time limit, else \"has nothing to show here\" (as Home does for the fixed `/approve.html`, with its no-page note on timeout). The App Store listing has no field for it and needs none. To build: `/panel.html` in auth-sig's site (keys, passkeys, recovery: for the account in its address) and in auth-multi's (people, approvals, what waits). Not the plugin's `page(account)`: that path is the service's to choose, and the host does not ask it today (slot.page).",
        hooks: ["watchSlots"],
        evidence: [
            at(HOME_MAIN, ["const putUp", "/approve.html?", "const noPage", "HELLO_WAIT_MS"], "/approve.html: a path fixed by Home; no page: a note on timeout"),
            at("packages/system/MultiAuth/plugin/wit/deps/supervisor-roles.wit", ["interface roles-hook-auth", "page: func(account: string)"], "page(account) -> path: the service's own choice"),
            at("packages/system/AuthSig/plugin/src/lib.rs", ["fn page", "\"/#/security\""], "auth-sig's page(): always /#/security"),
        ],
    },
    {
        id: "panel.framing",
        under: "slot.panel",
        screen: "Security",
        item: "Panel requirement 2: the panel may be framed only by Home and Accounts; every other page of an auth service refuses Accounts",
        class: "b",
        where: "the site settings of auth-sig, auth-multi and accounts",
        needs: "Policies per path exist (`_csp-paths`). In each auth service's site: `_csp-paths` gives `/panel.html` `frame-ancestors home.{{root}} accounts.{{root}}`; the site's `_csp` stays as it is (`frame-ancestors 'self' home.{{root}}`: Home frames an app's page, nothing else does). In accounts' `_csp`: `frame-src` names the origins it may frame; it names only `supervisor.{{root}}` today, so Accounts cannot frame any auth service's page. A policy cannot name \"whichever services the producers control\": either `frame-src *.{{root}}` (and panel.backed is the gate), or the list is written at build time.",
        hooks: [],
        evidence: [
            at("packages/user/Ipfs/query-service/src/site.rs", ["fn own_policy", "fn path_policies"], "_csp and _csp-paths: a policy per path"),
            at("packages/user/Home/site-settings/_csp-paths", [], "per-path policies in use"),
            at("packages/user/Supervisor/site-settings/_csp-paths", [], "per-path policies in use"),
            at("packages/user/Vault/site-settings/_csp-paths", [], "per-path policies in use"),
            at("packages/user/Ipfs/query-service/src/site.rs", ["DEFAULT_CSP", "\"frame-ancestors 'self';\""], "the default: frame-ancestors 'self'"),
            ...AUTH_CSP,
            at("packages/system/Accounts/site-settings/_csp", ["frame-src supervisor.{{root}}", "frame-ancestors 'self' home.{{root}}"]),
        ],
    },
    {
        id: "panel.node",
        under: "slot.panel",
        screen: "Security",
        item: "Panel requirement 2b: the node serves the panel's document to a frame of Accounts' page",
        class: "c",
        where: "http-server: the document of a frame is served to Home's page only",
        needs: "Today the node refuses a frame's document that any page but Home's asks of another app's host (`dockFrame`: the source must be the dock's app), so Accounts -> frame of an auth service gets a 403 before any policy is read. To build, in http-server and as narrow as the rest: also serve it when the source is a producer-controlled app (accounts), the destination is a frame, the path is exactly the fixed panel path, and the host is a producer-controlled auth service; billed and told no user, as the dock's frame is. A system service's behaviour: ask first.",
        hooks: [],
        evidence: [
            at("packages/system/HttpServer/src/HttpServer.cpp", ["No requests between app subdomains", "http_detail::betweenHosts"]),
            at("packages/system/HttpServer/include/services/system/HttpServerRequest.hpp", ["BetweenHosts betweenHosts", "bool dockFrame = psibase::iequal(cross.from, dockHost)"], "dockFrame: from the dock's app only"),
            at("packages/system/HttpServer/src/HttpServer.cpp", ["dockFrameDocument", "bool dockServed"], "how the dock's frame document is served: billable, as nobody"),
        ],
    },
    {
        id: "panel.depth",
        under: "slot.panel",
        screen: "Security",
        item: "Panel rule: Home, the Vault and the Supervisor are never framed below an app; the panel talks to the Home already at the top (holds today: keep it)",
        class: "a",
        where: "",
        needs: "",
        hooks: [],
        evidence: [
            at("packages/user/Home/site-settings/_csp", ["frame-ancestors 'none';"]),
            at("packages/user/Vault/site-settings/_csp", ["frame-ancestors 'none';"]),
            at("packages/user/Supervisor/site-settings/_csp", ["frame-ancestors 'self';"]),
            said("Home -> app -> auth service -> Home is an empty box today; if it were allowed it would be a full-authority Home addressed and placed by the auth service"),
            said("THE NARROWEST SHAPE, and the only one proposed: Home (top) -> a producer-controlled app -> the fixed panel path of a producer-controlled auth service. Nothing deeper, nothing else."),
        ],
    },
    {
        id: "panel.backed",
        under: "slot.panel",
        screen: "Security",
        item: "Panel requirement 3: only a service whose account the producers control is embedded, and its frame is sandboxed",
        class: "b",
        where: "accounts (asking auth-delg)",
        needs: "The sandbox is in the page: `sandbox=\"allow-scripts allow-same-origin\"` (no top navigation, no pop-ups, no forms, no downloads) and `allow` refusing publickey-credentials-get/create, camera, microphone. To build: accounts plugin answers `backed` for an auth service = its account's auth service is auth-delg and auth-delg `owner(service)` is the producers' account (the rule the supervisor's `verifiers.ts` already applies as \"owned now\"). No dock rule of that name is on this head: Home and the supervisor have no producers check, so this is the first one a page relies on.",
        hooks: ["watchSlots", "watchAuthServices"],
        evidence: [
            at(PAGE, ["PANEL_SANDBOX", "PANEL_ALLOW"]),
            at(DELG_QUERY, ["auto owner"]),
            at("packages/user/Supervisor/ui/src/host/verifiers.ts", ["OWNED NOW", "OWNER_AUTH"], "owned now: auth-delg, and its owner row"),
            at(HOME_MAIN, ["const frameFor", "allow-scripts allow-same-origin allow-forms allow-downloads"], "Home's frames for apps"),
        ],
    },
    {
        id: "panel.identity",
        under: "slot.panel",
        screen: "Security",
        item: "Panel requirement 4: the panel has no sign-in and no keys: it asks Home's frame (the top frame) who the person is and for signing; Accounts neither relays nor sees it",
        class: "h",
        where: "a page inside an app's frame is not answered by Home",
        needs: "THE MAIN HOST CHANGE. Today Home answers only its DIRECT child frames, a page's library talks to `window.parent`, and the supervisor refuses a frame three deep. To build: (1) Home `main.ts` `pageOfWindow`: also accept a window whose parent is the frame of the app Home is showing, whose origin is `<auth service>.<root>`, when that app is accounts and the service is the auth service of the account shown and producer-controlled (Home checks this itself, by its own query; it takes nothing from Accounts); the session it gives is for that origin, as for any app. (2) common-lib `dock.ts`: a page counts as in the dock only when `ancestorOrigins` is exactly [home]; the panel's case is exactly [accounts, home], and then it posts to `window.top`, never to its parent. (3) supervisor `host/origin.ts` `underDock`: one more ancestor for that case. The roles layer is the one grandchild Home hears today. The shape allowed is exactly Home (top) -> a producer-controlled app -> the fixed panel path of a producer-controlled auth service: nothing deeper, nothing else; the panel never gets a Home, Vault or Supervisor frame of its own (panel.depth).",
        hooks: [],
        evidence: [
            at(HOME_MAIN, ["const pageOfWindow", "shown.frame.contentWindow === source", "event.origin !== originOf(page.app, here)"], "the frame's own window, and the origin"),
            at(HOME_MAIN, ["\"ROLES_ASK\"", "submitAsked"], "ROLES_ASK, and ROLES_SUBMIT by way of submitAsked: the one grandchild heard"),
            at("packages/user/Home/ui/src/submit-asked.ts", ["ROLES_SUBMIT", "submitAsked"]),
            at(DOCK, ["WHEN A PAGE IS \"IN THE DOCK\"", "framedByDock", "above.length === 1", "window.parent.postMessage"], "in the dock: the ancestors are exactly the dock's origin"),
            at("packages/user/Supervisor/ui/src/host/origin.ts", ["underDock", "above.length === 2"], "exactly two ancestors"),
            at("packages/user/Supervisor/ui/src/host-entry.ts", ["const accepted", "event.source !== window.parent"]),
        ],
    },
    {
        id: "panel.prompts",
        under: "slot.panel",
        screen: "Security",
        item: "Panel requirement 5: every confirmation and passkey prompt is Home's own, over everything; never drawn in the panel or by Accounts",
        class: "h",
        where: "a page inside an app's frame is not answered by Home",
        needs: "Follows panel.identity: once Home hears the panel as the auth service's page, its signing goes through Home's carry and Home's approve sheet as any app's does, and the passkey is asked for by the vault's frame, the only one given the credential permission. The panel's frame is refused that permission (panel.backed), so it cannot ask for the passkey itself.",
        hooks: [],
        evidence: [at(HOME_MAIN, ["carry?.from(page.id, app, event.data)", "const putUp"], "carry.from; the approve frame"), at("packages/user/Supervisor/ui/src/vault-client.ts", ["el.allow = \"publickey-credentials-get\""], "the vault's frame only")],
    },
    {
        id: "panel.height",
        under: "slot.panel",
        screen: "Security",
        item: "Panel requirement 6: the one thing Accounts takes from the panel is its height",
        class: "b",
        where: "auth-sig and auth-multi (their panel page)",
        needs: "In the page: a message is taken only from a frame this page put there, of the origin it was put there for; a finite number, clamped to 120-1200 px; anything else is dropped. To build: the panel page posts its height (a number) to `window.parent` at accounts' origin. (A page's library already reports `{type: \"height\"}` to the dock; the panel's number to Accounts is apart from that.)",
        hooks: [],
        evidence: [at(PAGE, ["const heard", "panelHeight", "PANEL_HEIGHT"]), at(DOCK, ["const reportHeight", "post({ type: \"height\", height })"], "a page reports its height to the dock")],
    },
    {
        id: "panel.terminal",
        under: "slot.panel",
        screen: "Security",
        item: "Panel requirement 7: in the terminal, the auth service's own terminal view is shown under the card, by the same rules",
        class: "h",
        where: "the terminal's host shows one app's view at a time",
        needs: "The broker can show another app's view INSTEAD of the current one (for a decision); it has no nesting. To build: the terminal's host draws a second view in a region of the first, for an app the first names by account only, under the same rule (producer-controlled auth service of the account shown), keys and prompts staying the host's. auth-sig and auth-multi have terminal views to show; accounts' view then gets its Security tab.",
        hooks: [],
        evidence: [
            at("rust/psibase_broker/src/broker.rs", ["pub const PRESENT", "show_others_for"], "another app's view in place of the current one"),
            at("packages/system/AuthSig/cli-view", [], "its terminal view"),
            at("packages/system/MultiAuth/cli-view", [], "its terminal view"),
            at("packages/system/Accounts/cli-view/src/model.rs", ["pub const TABS", "[\"Profile\", \"Services\"]"], "accounts' view: Profile, Services"),
        ],
    },
    // What a panel shows is the auth service's own: these rows say what the mock's sample panels draw, and what each needs.
    {
        id: "keys.list",
        under: "slot.panel",
        screen: "Security",
        item: "Keys panel: the key list (\"Key #1\"): the owner key in the Owner card's frame, the active key in the Manager card's",
        class: "b",
        where: "auth-sig (its panel page)",
        needs: "The record has exactly two keys (owner, active), each `{verifier, key, seq}`; the auth-sig plugin's `status(account)` answers both (`owner`, `sign_in`). The list has one row a side today. THE NETWORK KEEPS NO DEVICE: no device name, no \"passkey\", no day a key was added, no count of devices (one key comes from the passkey, and every device with it makes the same key), so the panel draws none of it.",
        hooks: [],
        evidence: [
            at(AUTHSIG_HPP, ["struct AuthKey", "PSIO_REFLECT(AuthKey, verifier, key, seq)", "struct AuthRecord"], "AuthKey: verifier, key, seq; AuthRecord: owner, active, partner, pauseSeconds, freezeSeconds, state, pending, priorOwners"),
            at(AUTHSIG_API, ["pub struct KeyInfo", "fn status"], "KeyInfo: checker, checker_account, sequence, ending"),
        ],
    },
    {
        id: "keys.format",
        under: "slot.panel",
        screen: "Security",
        item: "Keys panel: a key's format as its value, and one menu of the formats the network offers (k1, r1, P-384, ML-DSA, Falcon; the quantum-resistant ones tagged; the current one marked)",
        class: "b",
        where: "auth-sig (its panel page)",
        needs: "The format is the key's `verifier`, by the checker accounts of each key type. For k1, r1 and P-384 they are read from the one table of key types and their checker accounts (common-lib verifier.ts, the twin of psibase/verifier: verify-k1; verify-r1 and verify-br1; verify-384); ML-DSA and Falcon, which no table has yet, are written in the mock (verify-mld, verify-fn5). No query lists the verify services. By default only verify services the producers stand behind are offered, others behind an explicit step (#2554); the mock's five are all the network's own.",
        hooks: [],
        evidence: [
            at(VERIFIER_RS, ["VERIFY_K1", "VERIFY_R1", "VERIFY_BR1", "VERIFY_384", "K1_VERIFIERS", "R1_VERIFIERS", "P384_VERIFIERS"], "the verifiers allowed for each key type"),
            at("packages/system/VerifyMlDsa/service/src/lib.rs", ["name = \"verify-mld\""]),
            at("packages/system/VerifyFalcon/service/src/lib.rs", ["name = \"verify-fn5\""]),
            at("packages/system/Accounts/ui/src/panels-mock.ts", ["KEY_FORMATS"]),
        ],
    },
    {
        id: "keys.format.k1",
        under: "slot.panel",
        screen: "Security",
        item: "Format k1",
        class: "b",
        where: "auth-sig (its panel page)",
        needs: "What every account has today: the vault makes an account's owner and active keys as secp256k1 keys, and auth-sig accepts verify-k1. Only the panel is missing.",
        hooks: [],
        evidence: [at("packages/user/Vault/ui/src/passkey/account-keys.ts", ["An account's keys and the guest key are secp256k1 keys"]), at(VERIFIER_RS, ["K1_VERIFIERS"])],
    },
    {
        id: "keys.format.r1",
        under: "slot.panel",
        screen: "Security",
        item: "Format r1",
        class: "h",
        where: "the vault makes an account's keys in one format (k1)",
        needs: "auth-sig accepts it (verify-r1, or verify-br1). The vault has the type's label and its rule (a private key from the type seed) but makes account keys as k1 only: it must make the account's key under `TYPE_LABEL.r1` and sign with it. No signer module of its own is built for r1.",
        hooks: [],
        evidence: [
            at(VERIFIER_RS, ["R1_VERIFIERS"]),
            at("packages/user/Vault/ui/src/passkey/account-keys.ts", ["TYPE_LABEL"], "k1, r1, p384"),
            at("packages/user/Vault/ui/src/passkey/signer-rules.ts", ["secp256k1PrivateKey", "p256PrivateKey", "p384PrivateKey"], "the rule of each key type: secp256k1, P-256, P-384"),
        ],
    },
    {
        id: "keys.format.p384",
        under: "slot.panel",
        screen: "Security",
        item: "Format P-384",
        class: "h",
        where: "the vault makes an account's keys in one format (k1)",
        needs: "auth-sig accepts it (verify-384), its signer module is built (VerifyP384/signer) and the vault has its rule. Missing: the vault making and using the account's key of this format, as for r1.",
        hooks: [],
        evidence: [at(VERIFIER_RS, ["VERIFY_384", "P384_VERIFIERS"]), at("CMakeLists.txt", ["VerifyP384Signer"], "the P-384 signer module"), at("packages/user/Vault/ui/src/passkey/account-keys.ts", ["TYPE_LABEL", "p384: accountNumber(\"verify-384\")"])],
    },
    {
        id: "keys.format.mldsa",
        under: "slot.panel",
        screen: "Security",
        item: "Format ML-DSA (quantum-resistant)",
        class: "c",
        where: "a quantum-resistant key as an account's key",
        needs: "The verify service exists (verify-mld) but is no account key type: auth-sig refuses a verifier that is not allowed for the key's type, and the key types are secp256k1, P-256, P-384. To build: the key type and its allowed verifier in auth-sig and in `verifier.rs`, a signer module, and the vault's rule for a key of this format from the type seed.",
        hooks: [],
        evidence: [
            at("packages/system/VerifyMlDsa/service/src/lib.rs", ["name = \"verify-mld\""]),
            at("packages/system/AuthSig/src/AuthSig.cpp", ["keyTypeName"], "the key types it names: secp256k1, P-256, P-384"),
            at(VERIFIER_RS, ["K1_VERIFIERS", "R1_VERIFIERS", "P384_VERIFIERS"]),
        ],
    },
    {
        id: "keys.format.falcon",
        under: "slot.panel",
        screen: "Security",
        item: "Format Falcon (quantum-resistant)",
        class: "c",
        where: "a quantum-resistant key as an account's key",
        needs: "As ML-DSA: the verify service exists (verify-fn5) and nothing else of it.",
        hooks: [],
        evidence: [at("packages/system/VerifyFalcon/service/src/lib.rs", ["name = \"verify-fn5\""]), at("packages/system/AuthSig/src/AuthSig.cpp", ["keyTypeName"])],
    },
    {
        id: "keys.format.change",
        under: "slot.panel",
        screen: "Security",
        item: "Keys panel: choosing another format: one confirming step (the key, from, to, that the passkey is asked for), then the row shows the new format and a new public key",
        class: "b",
        where: "auth-sig (its plugin and its panel page)",
        needs: "A new format is a NEW KEY of that format made from the same passkey (the type seed of that format), which replaces the public key on chain. The actions exist, each for the owner key only: the manager side is `setActive(active)`, at once; the owner side is `requestOwnerChange(owner, active)`: the account is paused while the change is pending, and it takes effect when the recovery partner confirms it, after which the old owner key has no power, or when the pause runs out, after which the old owner key stays among the prior owners for its freeze window. The auth-sig client plugin sends neither (it sends what a recovery partner answers, and says that what only the owner key may sign is done where that key is, the sign-in page's \"Account & keys\"; the sign-in page replaces the active key with `setActive` today): it needs both writes, at passkey freshness 0, the prompt being Home's (panel.prompts).",
        hooks: [],
        evidence: [
            at(AUTHSIG_HPP, ["setKeys", "setActive", "requestOwnerChange", "struct PriorOwnerKey"]),
            at(AUTHSIG_API, ["What only the account's owner key may sign is not sent from here"]),
            at(AUTHSIG_API, [], "its calls: none sends setActive or requestOwnerChange"),
            at("packages/user/Supervisor/ui/src/sign-in/manage.ts", ["const rotateActive", "\"setActive\""], "the sign-in page replaces the active key, signed with the owner key"),
        ],
    },
    {
        id: "keys.public",
        under: "slot.panel",
        screen: "Security",
        item: "Keys panel: the public key behind the row's Details (a short fingerprint, Copy)",
        class: "b",
        where: "auth-sig (its panel page)",
        needs: "`status(account)` answers the key's `ending` (its last characters); the whole key for Copy is in the service's query `account(name)`.",
        hooks: [],
        evidence: [at(AUTHSIG_API, ["pub struct KeyInfo", "pub ending"]), at("packages/system/AuthSig/src/RAuthSig.cpp", ["auto account(AccountNumber name)"])],
    },
    {
        id: "keys.recovery",
        under: "slot.panel",
        screen: "Security",
        item: "Keys panel (owner side): the recovery partner and the two waits (pause, freeze); Change",
        class: "b",
        where: "auth-sig (its plugin and its panel page)",
        needs: "Read: `status(account)`: `partner`, `pause_seconds`, `freeze_seconds`. Change: the plugin's writes for `requestPartnerChange` and `requestDelays` (it has none).",
        hooks: [],
        evidence: [at(AUTHSIG_API, ["pub struct Status"]), at(AUTHSIG_HPP, ["requestPartnerChange", "requestDelays"])],
    },
    {
        id: "keys.state",
        under: "slot.panel",
        screen: "Security",
        item: "Keys panel (owner side): the state (normal, paused, frozen) and a change that is pending",
        class: "b",
        where: "auth-sig (its panel page)",
        needs: "`status(account)`: `state`, `until`, `pending`, and `recovery_requests`: how many sets of new keys wait for the partner while the account is frozen. It is read with the record, by `status` and by `waiting` (what a recovery partner is told) alike: the member is an option, a number of a record that is told (0: none waits) and none only where no record is told (`found` is false); none is not 0, and a screen claims nothing of it then. The mock's panel draws no count. The earlier owner keys (up to three, each with the end of its window) are in the record and not in `status`: the mock does not draw them.",
        hooks: [],
        evidence: [
            at(AUTHSIG_API, ["pub struct Status", "pub recovery_requests", "fn status", "fn waiting"], "Status: state, until, pending; recovery_requests, an option: read with the record by `status` and by `waiting` alike, none only where no record is told"),
            at("packages/system/AuthSig/client-plugin/src/lib.rs", ["pub fn status_of", "recovery_requests: Some(record.recovery_requests)"], "what `status` answers of a record: the count with it"),
            at(AUTHSIG_HPP, ["enum class AccountState", "PSIO_REFLECT_ENUM(AccountState, normal, paused, frozen)"]),
        ],
    },
    {
        id: "keys.device",
        under: "slot.panel",
        screen: "Security",
        item: "Keys panel (manager side): \"On this device\": who is signed in here; set apart, with a device icon and no dates, and only for the account signed in here",
        class: "h",
        where: "a page inside an app's frame is not answered by Home",
        needs: "LOCAL STATE, never the network's. The one useful thing a device keeps is who is signed in on it, which Home tells a page (`pageSession`): the panel has it once Home answers it (panel.identity). What else is kept locally is not worth a person's eye and is not drawn: the vault's held root (ten minutes at most, sealed, in its own IndexedDB), a hint per passkey that it works with a password (localStorage), and the names of the accounts a passkey was used with (a note inside the passkey itself, or this browser's storage).",
        hooks: [],
        evidence: [
            at(HOME_MAIN, ["pageSession"], "the hello Home sends a page"),
            at("packages/user/Vault/ui/src/passkey/held.ts", ["What is kept, where and for how long", "KEEP_MS"]),
            at("packages/user/Vault/ui/src/passkey/hints.ts", ["HINT_KEY", "worksWithPassword"]),
            at("packages/user/Vault/ui/src/passkey/labels.ts", ["what the passkey carries", "PasskeyNotes"], "the notes a passkey carries"),
        ],
    },
    {
        id: "shared.people",
        under: "slot.panel",
        screen: "Security",
        item: "Shared accounts panel: the people of this side, how many must approve, what waits with Approve",
        class: "b",
        where: "auth-multi (its panel page)",
        needs: "auth-multi keeps ONE record an account (members with a level, `approvals_needed`, `control_needed`): the owner side is the members who approve with `control_needed`, the manager side those who approve with `approvals_needed`. `record(account)`, `proposals_of(account)` and `approve(id)` exist in its plugin; members are hidden from one who is no member unless the record is public.",
        hooks: [],
        evidence: [at("packages/system/MultiAuth/client-plugin/api/src/lib.rs", ["pub struct Record", "fn record", "fn proposals_of", "fn approve", "fn propose_set_record"]), at(MULTI_QUERY, ["fn record", "struct RecordView"])],
    },
    {
        id: "slot.page",
        screen: "Security",
        item: "The full-page control in the frame's title bar (an icon, with its label for a screen reader): the auth service's own page for this account",
        class: "h",
        where: "a page cannot ask where another app's page for an account is",
        needs: "Every role-aware auth plugin exports `page(account) -> path`: where the service's own page for the account lives, a path of its own site. The contract says of `wrap` alone that only the host may call it; `page` checks the account's name and nothing of its caller. The host calls the hook's `wrap`, `render`, `working-on` and `level`, never `page`, and the calls it offers to plugins have none for it. To build: the host offers it to accounts' plugin (or the accounts plugin is allowed the call), and the link is `https://<service>.<root><path>`. Of the pages: auth-multi's takes the account (`#/<account>/people`), union-vote's too (`/?union=<account>`); auth-sig's is about the signed-in user only; auth-delg's is about the account in use there (its `page` answers `/` for every account); auth-any, auth-none and auth-dyn have a plugin without the hook, and no page.",
        hooks: ["watchSlots"],
        evidence: [
            at("packages/system/MultiAuth/plugin/wit/deps/supervisor-roles.wit", ["page: func(account: string)", "Callable only by the host", "interface host", "render-action: func", "push-pre-approved: func"], "of the hook, `wrap` alone is the host's to call; the host's calls for plugins: none for a page"),
            at("packages/user/Supervisor/ui/src/supervisor.ts", ["ROLES_HOOK, \"wrap\"", "ROLES_HOOK, \"render\"", "ROLES_HOOK, \"working-on\"", "ROLES_HOOK, \"level\""], "the host's calls of the hook: none of `page`"),
            at("packages/system/MultiAuth/plugin/src/lib.rs", ["fn page", "/#/{account}/people"]),
            at("packages/system/AuthSig/plugin/src/lib.rs", ["fn page", "\"/#/security\""]),
            at("packages/system/AuthDelegate/plugin/src/lib.rs", ["fn page", "Ok(\"/\".to_string())"], "page(): /"),
            at("packages/system/AuthDelegate/ui/index.html", ["The page of the account in use at auth-delg"]),
            at("packages/user/UnionVote/plugin/src/lib.rs", ["fn page", "/?union={}"]),
            at("packages/system/AuthAny/plugin/wit/impl.wit", [], "no roles hook"),
            at("packages/system/AuthNone/plugin/wit/impl.wit", [], "no roles hook"),
            at("packages/system/AuthDyn/plugin/wit/impl.wit", [], "no roles hook"),
        ],
    },
    {
        id: "slot.unbacked",
        screen: "Security",
        item: "A service the producers do not stand behind: not embedded; a badge on its card and \"Open its page\"",
        class: "b",
        where: "accounts (asking auth-delg)",
        needs: "As panel.backed (who controls the service's account) and slot.page (the link).",
        hooks: ["watchSlots"],
        evidence: [at(DELG_QUERY, ["auto owner"])],
    },
    {
        id: "slot.nopanel",
        screen: "Security",
        item: "A service with no panel: its card and \"Open its page\"",
        class: "b",
        where: "accounts",
        needs: "As panel.address (a service with no `/panel.html` says nothing within the time limit) and slot.page.",
        hooks: ["watchSlots"],
        evidence: [
            at("CMakeLists.txt", ["NAME AuthAny", "NAME AuthNone"], "auth-any, auth-none: the site is the plugin alone"),
            at("CMakeLists.txt", ["NAME AuthDelegate"], "auth-delg: its site has pages of its own"),
            at("packages/system/AuthDelegate/ui", [], "no panel.html among them"),
        ],
    },
    {
        id: "slot.change",
        screen: "Security",
        item: "Change the owner / Change the manager: choose, then confirm",
        class: "c",
        where: SLOTS,
        needs: "The actions `setOwner` and `setManager` (owner.card), and the accounts plugin's write for each, at passkey freshness 0, guarded by accounts' own plugin. The nearest today: `setAuthServ` replaces the account's one auth service (its sender is the account; the new service must accept the account first). No plugin of accounts adds it.",
        hooks: ["changeSlot"],
        evidence: [ONE_SLOT, at(ACCOUNTS_HPP, ["setAuthServ"])],
    },
    {
        id: "slot.change.offered",
        screen: "Security",
        item: "The auth services the network offers, each a card with its description; only those the producers stand behind",
        class: "c",
        where: "a list of the auth services a network offers",
        needs: "Nothing lists them: the roles registry records which services answer `roleInfo`, the App Store has no kind for an auth service. Either a category in the App Store's listing (`category = \"auth\"`, set by `listIfReady`) or a table in accounts that an auth service adds itself to; then `backed` as panel.backed, and the description as slot.service.",
        hooks: ["watchAuthServices"],
        evidence: [
            at("packages/system/Roles/service/src/lib.rs", ["InformsTable"], "who answers roleInfo, not a directory"),
            at(STORE_QUERY, ["fn apps"], "apps(category, search)"),
            at("packages/system/Accounts/plugin/accounts/wit/world.wit", ["interface admin", "get-auth-services"], "reads the connected accounts' rows, no catalogue"),
        ],
    },
    {
        id: "slot.change.unbacked",
        screen: "Security",
        item: "\"Show services the producers do not stand behind\": an explicit step, a warning, each marked",
        class: "c",
        where: "a list of the auth services a network offers",
        needs: "As slot.change.offered; the rule of the step is the one for key types that are not the network's own (#2554: by default only what the producers stand behind).",
        hooks: ["watchAuthServices"],
        evidence: [at(VERIFIER_RS, ["K1_VERIFIERS", "R1_VERIFIERS", "P384_VERIFIERS"], "#2554: the verifiers allowed by default")],
    },
    {
        id: "slot.change.account",
        screen: "Security",
        item: "\"Another account\": a name, put right as it is typed and looked up",
        class: "b",
        where: "accounts (asking profiles)",
        needs: "accounts plugin: `getAccount(name)` of its own service (is there such an account), and profiles `profile(name)` for the card. Giving the slot to it is class c (slot.change).",
        hooks: ["watchPerson"],
        evidence: [RACCOUNTS, at(PROFILES_API, ["fn profile"])],
    },
    {
        id: "slot.change.confirm",
        screen: "Security",
        item: "The confirming step: who or what takes the slot, for the owner the one warning (it can do anything, and cannot be taken back), and that the owner signs it with the passkey",
        class: "c",
        where: SLOTS,
        needs: "As slot.change. Where several own the account, the change is a proposal of the owner's auth service (auth-multi `propose…`), approved in its panel.",
        hooks: ["changeSlot"],
        evidence: [ONE_SLOT, at("packages/system/MultiAuth/client-plugin/api/src/lib.rs", ["fn propose_set_record"], "a change that waits for approvals")],
    },
    {
        id: "slot.change.ready",
        under: "slot.change.confirm",
        screen: "Security",
        item: "Change requirement: the new auth service is set up for the account before the slot names it (no sentence on the page says so: the flow does it)",
        class: "c",
        where: "an auth service saying it is ready for an account, before a slot names it",
        needs: "So that a slot is never given to a service that has nothing for the account (no key, no member: the account would be lost). Today `setAuthServ` asks the new service `canAuthUserSys(account)`; keep that check in `setOwner` / `setManager`, and the set-up happens in the service's own panel or page for that account BEFORE the change is sent.",
        hooks: ["changeSlot"],
        evidence: [at("packages/system/Accounts/service-rs/src/lib.rs", ["fn assign_auth", "canAuthUserSys", "fn setAuthServ"], "the new service must accept the account")],
    },
    {
        id: "slot.waiting",
        screen: "Security",
        item: "A change of the owner or the manager that waits for the other owners",
        class: "c",
        where: SLOTS,
        needs: "As slot.change.confirm: the owner's auth service says what waits for an account in words (auth-multi `proposalsOf(account)` has them); approving is in its panel.",
        hooks: ["watchSlots"],
        evidence: [at(MULTI_QUERY, ["fn record", "fn proposalsOf", "fn mayAct"])],
    },
    // -------------------------------------------------------------- Services
    {
        id: "services.status",
        screen: "Services",
        item: "Whether the account runs a service, and since when",
        class: "b",
        where: "accounts (asking setcode)",
        needs: "accounts plugin: a read of setcode's query `code(account)` (accounts is setcode's front). \"Since\" is class c: setcode keeps no time. Until then the live page says nothing of it.",
        hooks: ["watchServices"],
        evidence: [
            at(SETCODE_QUERY, ["auto code(AccountNumber account)"], "the code row or none"),
            at("rust/psibase_broker/src/broker.rs", ["pub const FRONT", "(\"setcode\", \"accounts\")"], "setcode -> accounts"),
            at(LIVE, ["watchServices", "known: false"], "services: not known"),
        ],
    },
    {
        id: "services.listing",
        screen: "Services",
        item: "The App Store listing of the package: icon, name, publisher, the version installed, a short description",
        class: "c",
        where: "which installed package an account belongs to, and a listing that names its package",
        needs: "Name, line, icon and publisher exist: accounts plugin asking the App Store's `app(account)` (class b). The VERSION and the package do not join up: the store's `Card.version` is the id of the listed folder, not the package's version, and a listing names one account, not a package; the packages service keeps name, version, accounts and services per installed package but has no query from an account to its package (only `installed()`, all of them). To build: packages: an index and query `packageOf(account)`; appstore: the listing carries the package's name (or `app(account)` answers it by asking packages).",
        hooks: ["watchServices"],
        evidence: [
            at(STORE_QUERY, ["fn app", "struct Card", "The id of the listed folder"], "app(account); Card: version is the folder's id"),
            at("packages/user/AppStore/service/src/lib.rs", ["pub struct Listing"], "app, name, line, category, folder…: no package"),
            PACKAGES_HPP,
            at("packages/user/Packages/src/RPackages.cpp", ["auto installed", "auto package", "auto packages"], "installed, package(owner, name, version), packages: none by account"),
        ],
    },
    {
        id: "services.contains",
        screen: "Services",
        item: "\"In this package\": the accounts and services it contains, this account marked",
        class: "c",
        where: "which installed package an account belongs to, and a listing that names its package",
        needs: "As services.listing: `packageOf(account)` answers `accounts` and `services`; the few words beside each are the listing's to give (a line per account in the package's listing), else the row is the name alone.",
        hooks: ["watchServices"],
        evidence: [PACKAGES_HPP],
    },
    {
        id: "services.manage",
        screen: "Services",
        item: "\"Manage in the App Store\": versions, upgrades and publishing are there",
        class: "b",
        where: "appstore (its page)",
        needs: "The link works as an address today (`https://appstore.<root>/app/<account>`: the app's page); accounts' page needs only services.listing to know there is one. What the App Store lacks is the managing itself: its page for a publisher shows the listing (`myApps`, `myCards`), not the package's versions or an upgrade. See services.replace.",
        hooks: ["watchServices"],
        evidence: [at("packages/user/AppStore/ui/src/app.tsx", ["the front page (/) and an app's page (/app/<account>)"]), at(STORE_QUERY, ["fn apps", "fn app", "fn myApps", "fn myCards"])],
    },
    {
        id: "services.replace",
        under: "services.manage",
        screen: "Services",
        item: "Replace a service's program from a file: MOVES TO THE APP STORE (works in the terminal today, and stays there until it has)",
        class: "h",
        where: "a file chooser for an app's page; and the App Store has no upgrade",
        needs: "Not on the Accounts page in the design. Today it works in accounts' terminal view (choose a file, see it checked, confirm: the plugin's `choose_program` and `replace_program`), and the live page says in one sentence that it is done there. For the App Store to take it over: (1) the host shows its file chooser for a page in a browser (Home's frame, on the plugin's behalf: the page never holds the file); (2) the App Store's publisher page installs a version of a package (packages `postinstall` and setcode through accounts' plugin, which stays the guard: the \"Apps you always trust\" rows); (3) then accounts' terminal view drops its own replacing and points to the App Store.",
        hooks: [],
        evidence: [
            at(ACCOUNTS_API, ["fn choose_program", "fn replace_program"]),
            at("packages/user/Supervisor/ui/src/host/host.ts", ["case \"pick_files\"", "case \"save_file\"", "isTerminal(page)"], "for the terminal page"),
            at("packages/system/Accounts/cli-view/src/lib.rs", ["Ask::ChooseProgram", "choose_program()"], "the terminal view"),
        ],
    },
    {
        id: "services.none",
        screen: "Services",
        item: "An account that runs nothing: one sentence, and \"List your app in the App Store\"",
        class: "b",
        where: "accounts (asking setcode), and appstore (its page)",
        needs: "As services.status (to know it runs none). The App Store has no address that starts a listing for an account: its page to publish from (`myApps`) is reached from its front page.",
        hooks: ["watchServices", "links"],
        evidence: [at(SETCODE_QUERY, ["auto code(AccountNumber account)"]), at(STORE_QUERY, ["fn myApps"])],
    },
    {
        id: "services.unlisted",
        screen: "Services",
        item: "A service that is in no listing: said so, with \"List it in the App Store\"",
        class: "b",
        where: "accounts (asking setcode and appstore)",
        needs: "accounts plugin: setcode `code(account)` answers a row and the App Store's `app(account)` answers none.",
        hooks: ["watchServices", "links"],
        evidence: [at(SETCODE_QUERY, ["auto code(AccountNumber account)"]), at(STORE_QUERY, ["fn app"], "app(account): none where it is not listed")],
    },
    {
        id: "services.requests",
        screen: "Services",
        item: "Another app asks to update a service, or to publish an account's pages or take them down: Allow / Don't allow / Always trust. The same sheet for the ONE request of an address, on the approval page (approve.html)",
        class: "a",
        where: "",
        needs: "",
        hooks: ["watchRequests", "watchPageRequests", "watchRequest", "answerRequest", "onPresent", "own"],
        evidence: [
            at(ACCOUNTS_API, ["fn live"], "the queries \"requests\" and \"pageRequests\", answered from what the plugin holds and pushed again when a decision is written"),
            at(ACCOUNTS_API, ["fn answer_request"], "of either kind of request"),
            at("packages/system/Accounts/ui/src/queries/requests.graphql"),
            at("packages/system/Accounts/ui/src/queries/page-requests.graphql"),
            at("packages/system/Accounts/client-plugin/api/schema.graphql", ["request(id: String!)", "pageRequest(id: String!)"], "the one request of an id, none where it does not wait"),
            at("packages/system/Accounts/ui/src/queries/request.graphql", [], "the approval page's one query"),
            at("packages/system/Accounts/ui/approve.html", [], "the approval page"),
            at("packages/system/Accounts/ui/src/approve.ts", [], "the approval page"),
            at("packages/system/Accounts/ui/src/request-sheet.ts", [], "the sheet both pages draw"),
            at(ACCOUNTS_API, ["pub fn question", "pub fn always"], "the question's words are the plugin's: \"replace the program of\""),
            at(ACCOUNTS_API, ["pub fn pages_question", "pub fn no_pages_question"], "and about pages: \"publish the pages of\", \"take down the pages of\", which has no \"always\""),
        ],
    },
    {
        id: "services.trusted",
        screen: "Services",
        item: "Apps you always trust, each with Remove",
        class: "a",
        where: "",
        needs: "",
        hooks: ["watchTrusted", "distrust", "watchTrustedPages", "distrustEntry"],
        evidence: [
            at(ACCOUNTS_API, ["fn live"], "the queries \"trusted\" and \"trustedPages\": the apps trusted to publish pages are a list of their own"),
            at(ACCOUNTS_API, ["fn distrust", "fn distrust_entry"], "distrust_entry: the row's kind is handed back"),
            at("packages/system/Accounts/ui/src/queries/trusted.graphql"),
            at("packages/system/Accounts/ui/src/queries/trusted-pages.graphql"),
            at("packages/system/Accounts/client-plugin/src/lib.rs", ["pub struct Asked", "pub struct Trusted", "pub struct AskedEntry", "pub struct TrustedEntry"], "the rows are the accounts plugin's own"),
        ],
    },
];

export const CLASS_WORDS: Record<StatusClass, string> = { a: "works today", b: "needs an app's plugin, page or setting", c: "needs chain support", h: "needs host support" };
const MARK: Record<StatusClass, (row: SpecRow) => string> = {
    a: () => "works today",
    b: (row) => `needs ${row.where}`,
    c: (row) => `needs chain support: ${row.where}`,
    h: (row) => `needs host support: ${row.where}`,
};
/** The marker of an item, as the mock shows it. */
export const markWords = (row: SpecRow): string => MARK[row.class](row);
export const specOf = (id: string): SpecRow | undefined => SPEC.find((row) => row.id === id);
/** The requirements of an item: the rows under it. */
export const under = (id: string): SpecRow[] => SPEC.filter((row) => row.under === id);

/** The build list: the rows by what is needed, the chain's first. Each group: what to build, and the items it unblocks. */
export const buildList = (): { kind: string; what: string; rows: SpecRow[] }[] => {
    const groups: { kind: string; what: string; rows: SpecRow[] }[] = [];
    const kinds: [StatusClass, string][] = [
        ["c", "Chain service change"],
        ["b", "App change (a plugin call, a page or a site setting)"],
        ["h", "Host support"],
        ["a", "Page only (works today)"],
    ];
    for (const [status, kind] of kinds)
        for (const row of SPEC.filter((one) => one.class === status)) {
            const what = status === "a" ? "Nothing: the accounts plugin answers these" : status === "b" ? `In ${row.where}` : row.where.replace(/^./, (first) => first.toUpperCase());
            const group = groups.find((one) => one.kind === kind && one.what === what);
            if (group) group.rows.push(row);
            else groups.push({ kind, what, rows: [row] });
        }
    return groups;
};

/** SPEC.md, whole. */
export const specMarkdown = (): string => {
    const cell = (text: string) => text.replace(/\|/g, "\\|");
    const count = (status: StatusClass) => SPEC.filter((row) => row.class === status).length;
    const lines = [
        "# Accounts page: what is designed, and what each item needs",
        "",
        "GENERATED from `src/spec-status.ts` by `scripts/write-spec.mjs` (`yarn mock` runs it). Do not edit: change the table and build the mock.",
        "Whoever changes the table runs `node --no-warnings scripts/write-spec.mjs --check`: it writes nothing, and says where this file is not the table written out or a cited file or name is not in the tree. No test runs it.",
        "",
        "The mock (`yarn mock`, then `mock-dist/index.html`) is the design, complete: nothing is left out of it for not being built.",
        "Its strip has **Build status** (a marker on every item) and **What to build** (this list). The live page shows class **a** only:",
        "an item of class b, c or h is absent there until it is built, never dead or faked. (Replacing a service's program works in the",
        "terminal today; the live page has a plain sentence saying so.) A row marked *requirement* is not a thing on the page: it is",
        "something the item it names needs before it can be real (the embedded control panel has its frame's rules, and what each service's panel shows).",
        "",
        `- **a** works today: ${count("a")} items`,
        `- **b** needs a call in a client plugin, or a page or site setting, of an app that exists: ${count("b")} items`,
        `- **c** needs chain support: ${count("c")} items`,
        `- **h** needs host support (Home's frame, the supervisor, the terminal's host): ${count("h")} items`,
        "",
        "## What to build",
        "",
    ];
    let kind = "";
    for (const group of buildList()) {
        if (group.kind !== kind) lines.push(`### ${(kind = group.kind)}`, "");
        lines.push(`**${group.what}**`, "");
        for (const row of group.rows) lines.push(`- ${row.screen}: ${row.item} (\`${row.id}\`${row.under ? `, requirement of \`${row.under}\`` : ""})${row.needs ? `\n  - ${row.needs}` : ""}`);
        lines.push("");
    }
    lines.push(
        "## Every item, by screen",
        "",
        "Evidence is a file of this repository, then in code type the things in it that the item leans on (a function, a field, a constant, an action, a heading),",
        "each written as the file writes it, so that a search of the file finds it; then, in brackets, what they show.",
        "",
        "| Screen | Item | Class | Needs | Hooks | Evidence |",
        "|---|---|---|---|---|---|",
    );
    for (const row of SPEC)
        lines.push(`| ${row.screen} | ${cell(row.item)} (\`${row.id}\`${row.under ? `, requirement of \`${row.under}\`` : ""}) | ${row.class}: ${cell(markWords(row))} | ${cell(row.needs)} | ${row.hooks.map((hook) => `\`${hook}\``).join(", ")} | ${row.evidence.map((cite) => cell(citeWords(cite))).join("; ")} |`);
    lines.push("");
    return lines.join("\n");
};
