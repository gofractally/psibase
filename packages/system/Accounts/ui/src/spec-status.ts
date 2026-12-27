// THE BUILD STATUS OF THE ACCOUNTS PAGE: one table, item by item.
//
// The mock is the design, complete. This table says, for every item on its
// three tabs and for every hook of the contract (hooks.ts), what stands
// between the design and the live page:
//   a  works today: the accounts client plugin answers it
//   b  needs a call in a client plugin, or a page or site setting, of an app that exists (which, and what)
//   c  needs chain support: the services keep no such thing today
//   h  needs host support: Home's frame, the supervisor or the terminal's host does not offer it yet
// with the evidence, as file:line of this repository.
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
// (This file is also run by node as it is, to write SPEC.md: types only,
// nothing a type stripper cannot erase.)
import type { AccountsHooks } from "./hooks";

export type Hook = keyof AccountsHooks;
export type StatusClass = "a" | "b" | "c" | "h";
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
    /** file:line, from the repository's root. */
    evidence: string[];
    /** The item this row is a requirement of; absent: it is an item the page draws. */
    under?: string;
};

const ACCOUNTS_API = "packages/system/Accounts/client-plugin/api/src/lib.rs";
const ACCOUNTS_HPP = "packages/system/Accounts/include/services/system/Accounts.hpp";
const RACCOUNTS = "packages/system/Accounts/src/RAccounts.cpp:86-90 (getAccount, getAccounts: each row has authService)";
const AUTHSIG_API = "packages/system/AuthSig/client-plugin/api/src/lib.rs";
const AUTHSIG_HPP = "packages/system/AuthSig/include/services/system/AuthSig.hpp";
const MULTI_QUERY = "packages/system/MultiAuth/query-service/src/lib.rs";
const DELG_QUERY = "packages/system/AuthDelegate/src/RAuthDelegate.cpp";
const PROFILES_API = "packages/user/Profiles/client-plugin/api/src/lib.rs";
const ROLES_API = "packages/system/Roles/client-plugin/api/src/lib.rs";
const STORE_QUERY = "packages/user/AppStore/query-service/src/lib.rs";
const PACKAGES_HPP = "packages/user/Packages/include/services/user/Packages.hpp:104-131 (InstalledPackage: name, version, description, accounts, services, owner)";
const HOME_MAIN = "packages/user/Home/ui/src/main.ts";
const DOCK = "packages/user/CommonApi/common/packages/common-lib/src/dock.ts";
const LIVE = "packages/system/Accounts/ui/src/hooks-live.ts";
const PAGE = "packages/system/Accounts/ui/src/page.ts";
/** A page talks only to its own app's plugin: so each read of another app is a call the accounts plugin makes. */
const ONLY_OWN = "doc/src/specifications/app-architecture/client-plugins.md:44";
const ONE_SLOT = `${ACCOUNTS_HPP}:29-50 (the account row: accountNum, authService, authSequence, txSequence; ONE auth service, no owner, no manager)`;
const SLOTS = "an owner slot and a manager slot on the account";
const SLOTS_NEEDS =
    "accounts service: two slots on the account row in place of the one `authService`, each naming an account or an auth service (owner: the last word, and the only one that sets either slot; manager: everything else), `setOwner` and `setManager` authorized by the owner, and both in `getAccount`. Transact asks the manager's auth for an account's actions and the owner's for these two. This changes a declared row and action of a system service: ask before a chain is meant to live.";
const AUTH_CSP = "packages/system/AuthSig/ui/site/_csp, packages/system/MultiAuth/ui/site/_csp (frame-ancestors 'self' home.{{root}}: for the whole site)";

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
        evidence: [`${LIVE} (common-lib's clientPlugin: state, onState, networkName; in Home: common-lib's dock and onlyInHome)`],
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
        evidence: [`${LIVE} (profile: the name asked for)`],
    },
    {
        id: "profile.access.self",
        screen: "Profile",
        item: "\"Signed in\"",
        class: "a",
        where: "",
        needs: "",
        hooks: ["watchProfile"],
        evidence: [`${LIVE} (profile: access is 'self' where the name is the session's)`],
    },
    {
        id: "profile.access.other",
        screen: "Profile",
        item: "\"Your passkey\" / \"Owner · Manager\" / \"Owner\" / \"Manager\" / \"One of its owners\" / \"One of its managers\" / \"View only\"",
        class: "c",
        where: SLOTS,
        needs: "The two slots and a query of them. Until then only what the roles registry knows can be said: accounts plugin -> roles `roles_of` (class b).",
        hooks: ["watchProfile"],
        evidence: [ONE_SLOT, `${ROLES_API}:42 (roles_of: the accounts a person may act as)`],
    },
    {
        id: "profile.about",
        screen: "Profile",
        item: "Display name, short bio, picture",
        class: "b",
        where: "accounts (asking profiles)",
        needs: "accounts plugin: a read that asks the profiles plugin `profile(account)`.",
        hooks: ["watchProfile"],
        evidence: [`${PROFILES_API}:112 (profile)`, `${PROFILES_API}:55-64 (Profile: display_name, bio, avatar)`, ONLY_OWN],
    },
    {
        id: "profile.about.edit",
        screen: "Profile",
        item: "Edit the name and the words in place; Save",
        class: "b",
        where: "accounts (asking profiles)",
        needs: "accounts plugin: a write that hands its transaction to the profiles plugin `save` (and `set_picture` for the picture).",
        hooks: ["saveAbout"],
        evidence: [`${PROFILES_API}:137 (save)`, `${PROFILES_API}:143 (set_picture)`],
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
        evidence: ["packages/user/Invite/include/services/user/Invite.hpp:221-225 (consumed: to the inviter's session and nobody else)", "packages/user/Invite/client-plugin/api/src/lib.rs:154 (made_me: only about the signed-in account, for an id it knows)"],
    },
    {
        id: "profile.kind",
        screen: "Profile",
        item: "A person's account, or one that runs a service (opens the Services tab)",
        class: "b",
        where: "accounts (asking setcode)",
        needs: "accounts plugin: a read of setcode's query `code(account)` (accounts is setcode's front). The same call as services.status.",
        hooks: ["watchProfile"],
        evidence: ["packages/system/SetCode/src/RSetCode.cpp:71 (code(account))", `${LIVE} (services: not known today)`],
    },
    {
        id: "profile.related",
        screen: "Profile",
        item: "Accounts this account owns or manages, each opening its page",
        class: "c",
        where: `${SLOTS}, looked up from the holder's side`,
        needs: "The two slots, and a query by owner and by manager. The nearest today: auth-delg `owned(account)` (accounts whose one auth service is auth-delg with this owner), auth-dyn `get_managed(manager)`, roles `roles_of`.",
        hooks: ["watchProfile"],
        evidence: [ONE_SLOT, `${DELG_QUERY}:15-21 (owned)`, "packages/system/AuthDyn/query-service/src/lib.rs:14-45 (get_management, get_managed)", `${ROLES_API}:42 (roles_of)`],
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
        evidence: [ONE_SLOT, `${ACCOUNTS_HPP}:150-151 (setAuthServ: the account sets its own one auth service)`, RACCOUNTS, `${ACCOUNTS_API}:178-252 (the plugin's calls: none reads the accounts service)`],
    },
    {
        id: "manager.card",
        screen: "Security",
        item: "Manager card: who or what holds the manager slot, always shown as its own holder (never \"the same as the owner\"); a section that opens and closes like the owner's",
        class: "c",
        where: SLOTS,
        needs: "As owner.card. For an account that signs with keys the two sides exist today INSIDE auth-sig: its record has an owner key and an active key, and the Manager card's frame shows the active key (keys.list). auth-dyn keeps a `manager` per account.",
        hooks: ["watchSlots"],
        evidence: [ONE_SLOT, "packages/system/AuthSig/include/services/system/AuthSig.hpp:176-182 (owner, active)", "packages/system/AuthDyn/service/src/lib.rs:21-25 (Management.manager)"],
    },
    {
        id: "slot.person",
        screen: "Security",
        item: "The holder is an individual account: the person's card (picture, name, account name)",
        class: "c",
        where: SLOTS,
        needs: "A slot that names an account. Today an account is another's only through auth-delg (the account's one auth service is auth-delg, whose `owner(account)` names the owner): with the slots, auth-delg is the 1:1 case and is not needed for it. The card's picture and name: accounts plugin asking profiles `profile(account)` (class b).",
        hooks: ["watchSlots"],
        evidence: [ONE_SLOT, `${DELG_QUERY}:24-25 (owner(account))`, `${PROFILES_API}:112 (profile)`],
    },
    {
        id: "slot.service",
        screen: "Security",
        item: "The holder is an auth service: its card (icon, name, who publishes it). The signature service is \"Keys\", with a key icon",
        class: "b",
        where: "accounts (asking appstore)",
        needs: "accounts plugin: a read that asks the App Store's `app(account)` for the auth service's listing: `card.name`, `card.icon`, `developer_name` (`card.line` is shown only in the list a person chooses from). The name is the service's own to set in its listing: the mock uses \"Keys\" for auth-sig. Only auth-multi lists itself today (\"Shared accounts\"): auth-sig, auth-delg, auth-any, auth-dyn and union-vote need a listing (`appstore.listIfReady` in their postinstall, with `profile.json` and an icon in the site), or the card says \"Not listed in the App Store\" and shows the account's name. Which slot the card is in is class c (owner.card).",
        hooks: ["watchSlots"],
        evidence: [`${STORE_QUERY}:400 (app(account) -> AppPage)`, `${STORE_QUERY}:65-87 (Card: name, line, icon, control)`, "packages/system/MultiAuth/service/Cargo.toml:30-37 (auth-multi lists itself: name, line, category)", "CMakeLists.txt:1547, 1629, 1642 (the other auth services: a package DESCRIPTION only, no icon, no publisher)", ONLY_OWN],
    },
    {
        id: "slot.summary",
        screen: "Security",
        item: "The one line the auth service reports of this account (\"Passkey\", \"3 people, any 2\")",
        class: "c",
        where: "a summary line that an auth service answers for an account",
        needs: "One query every auth service answers, `summary(account) -> String` (a person's words, made by the service: Accounts shows it as it is and reads nothing else). None has it: `roles::RoleInfo` says only public / waiting / ready. The parts exist per service (auth-sig `account(name)`: keys and partner; auth-multi `record(account)`: members and approvalsNeeded, hidden from non-members unless public; auth-delg `owner(account)`), but Accounts must not know each service's records.",
        hooks: ["watchSlots"],
        evidence: ["packages/system/Roles/service/src/lib.rs:76-88 (RoleInfo: public, waiting, ready)", "packages/system/AuthSig/src/RAuthSig.cpp:287-293 (account(name))", `${MULTI_QUERY}:80-104 (record)`, `${DELG_QUERY}:24-25 (owner)`],
    },
    {
        id: "slot.panel",
        screen: "Security",
        item: "The auth service's own control panel for this slot of this account, in a frame like a small window: its title bar has the service's icon and name and nothing else; it is shown when the card is open",
        class: "h",
        where: "a page inside an app's frame is not answered by Home",
        needs: "The frame itself is in the page (sandboxed, sized by one number). Showing a real panel in it needs the panel.* rows under this one; what the panel of each service shows is the keys.* and shared.* rows (the mock's sample panels: src/panels-mock.ts). No auth service has a page meant for it today: auth-sig's page is about the signed-in user only (its People and Waiting tabs show sample data), auth-multi's takes the account in its hash, the others have no page.",
        hooks: ["watchSlots"],
        evidence: [`${PAGE} (drawPanel: sandbox, allow, the height)`, "packages/system/AuthSig/ui/site/page-config.js:2 (shared: false), packages/system/AuthSig/ui/site/hooks.js:136 (sample data)", "packages/system/MultiAuth/ui/site/page-config.js:1-3 (#/<account>/people)"],
    },
    {
        id: "panel.address",
        under: "slot.panel",
        screen: "Security",
        item: "Panel requirement 1: the panel's address is never taken from chain data or from the address bar",
        class: "b",
        where: "auth-sig and auth-multi (a page each), and accounts",
        needs: "The address is made by the accounts plugin and by nothing else: `https://<auth service's account>.<root>/panel.html?account=<account>&slot=owner|manager`, the service's account being the one read from the account row, the path fixed. An auth service says it has a panel by HAVING that file: Accounts frames the path and shows the panel only once it has said its height within a time limit, else \"has nothing to show here\" (as Home does for the fixed `/approve.html`, with its no-page note on timeout). The App Store listing has no field for it and needs none. To build: `/panel.html` in auth-sig's site (keys, passkeys, recovery: for the account in its address) and in auth-multi's (people, approvals, what waits). Not the plugin's `page(account)`: that path is the service's to choose and only Home may ask it.",
        hooks: ["watchSlots"],
        evidence: [`${HOME_MAIN}:3487, 3914-3917 (/approve.html: a path fixed by Home), 3949-3955 (no page: a note on timeout)`, "packages/system/MultiAuth/plugin/wit/deps/supervisor-roles.wit:108-109 (page(account) -> path: the service's own choice, for the host only)", "packages/system/AuthSig/plugin/src/lib.rs:486-488 (auth-sig's page(): always /#/security)"],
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
        evidence: ["packages/user/Ipfs/query-service/src/site.rs:22-27, 147-170 (_csp and _csp-paths: a policy per path)", "packages/user/Home/site-settings/_csp-paths, packages/user/Supervisor/site-settings/_csp-paths, packages/user/Vault/site-settings/_csp-paths (per-path policies in use)", "packages/user/Ipfs/query-service/src/site.rs:88-100 (the default: frame-ancestors 'self')", AUTH_CSP, "packages/system/Accounts/site-settings/_csp (frame-src supervisor.{{root}}; frame-ancestors 'self' home.{{root}})"],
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
        evidence: ["packages/system/HttpServer/src/HttpServer.cpp:1118-1181 (no requests between app subdomains; dockFrame at 1165-1168: from the dock's app only)", "packages/system/HttpServer/src/HttpServer.cpp:1291-1313 (how the dock's frame document is served: billable, as nobody)"],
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
            "packages/user/Home/site-settings/_csp, packages/user/Vault/site-settings/_csp (frame-ancestors 'none'), packages/user/Supervisor/site-settings/_csp (frame-ancestors 'self'): Home -> app -> auth service -> Home is an empty box today; if it were allowed it would be a full-authority Home addressed and placed by the auth service",
            "THE NARROWEST SHAPE, and the only one proposed: Home (top) -> a producer-controlled app -> the fixed panel path of a producer-controlled auth service. Nothing deeper, nothing else.",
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
        evidence: [`${PAGE} (PANEL_SANDBOX, PANEL_ALLOW)`, `${DELG_QUERY}:24-25 (owner(account))`, "packages/user/Supervisor/ui/src/host/verifiers.ts:27-35, 112 (owned now: auth-delg, and its owner row)", `${HOME_MAIN}:364-367 (Home's frames for apps: allow-scripts allow-same-origin allow-forms allow-downloads)`],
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
        evidence: [`${HOME_MAIN}:473-476 (pageOfWindow: shown.frame.contentWindow === source), 3212-3215 (and the origin)`, `${HOME_MAIN}:3814-3832 (ROLES_ASK, ROLES_SUBMIT: the one grandchild heard)`, `${DOCK}:18-40 (in the dock: the ancestors are exactly the dock's origin), 168-174 (framedByDock: ancestorOrigins.length === 1), 479 (window.parent.postMessage), 696`, "packages/user/Supervisor/ui/src/host/origin.ts:97-99 (underDock: exactly two ancestors)", "packages/user/Supervisor/ui/src/host-entry.ts:250-255"],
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
        evidence: [`${HOME_MAIN}:3218 (carry.from), 3908 (the approve frame)`, "packages/user/Home/ui/src/vault-client.ts:82 (publickey-credentials-get: the vault's frame only)"],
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
        evidence: [`${PAGE} (heard, panelHeight, PANEL_HEIGHT)`, `${DOCK}:500-505, 598-610 (a page reports its height to the dock)`],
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
        evidence: ["rust/psibase_broker/src/broker.rs:155, 581 (another app's view in place of the current one)", "packages/system/AuthSig/cli-view, packages/system/MultiAuth/cli-view (their terminal views)", "packages/system/Accounts/cli-view/src/model.rs:13-19 (accounts' view: Profile, Services)"],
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
        evidence: [`${AUTHSIG_HPP}:65-76 (AuthKey: verifier, key, seq), 176-204 (AuthRecord: owner, active, partner, pauseSeconds, freezeSeconds, state, pending, priorOwners)`, `${AUTHSIG_API}:19-40 (KeyInfo: checker, checker_account, sequence, ending), 83 (status)`],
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
        evidence: ["rust/psibase/src/verifier.rs:28-47 (VERIFY_K1, VERIFY_R1, VERIFY_BR1, VERIFY_384; the verifiers allowed for each key type)", "packages/system/VerifyMlDsa/service/src/lib.rs:12 (verify-mld), packages/system/VerifyFalcon/service/src/lib.rs:15 (verify-fn5)", "packages/system/Accounts/ui/src/panels-mock.ts (KEY_FORMATS)"],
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
        evidence: ["packages/user/Vault/ui/src/passkey/account-keys.ts:20-21 (an account's keys are secp256k1 keys today)", "rust/psibase/src/verifier.rs:45 (K1_VERIFIERS)"],
    },
    {
        id: "keys.format.r1",
        under: "slot.panel",
        screen: "Security",
        item: "Format r1",
        class: "h",
        where: "the vault makes an account's keys in one format (k1)",
        needs: "auth-sig accepts it (verify-r1, or verify-br1). The vault has the type's label and its rule (a private key from the type seed) but makes account keys as k1 only: it must make the account's key under `VERIFIER.r1` and sign with it. No signer module of its own is built for r1.",
        hooks: [],
        evidence: ["rust/psibase/src/verifier.rs:46 (R1_VERIFIERS)", "packages/user/Vault/ui/src/passkey/account-keys.ts:262-269 (VERIFIER: k1, r1, p384)", "packages/user/Vault/ui/src/passkey/signer-rules.ts (the rule of each key type: secp256k1, P-256, P-384)"],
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
        evidence: ["rust/psibase/src/verifier.rs:42, 47 (VERIFY_384, P384_VERIFIERS)", "CMakeLists.txt:658-663 (the P-384 signer module)", "packages/user/Vault/ui/src/passkey/account-keys.ts:267-268"],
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
        evidence: ["packages/system/VerifyMlDsa/service/src/lib.rs:12", "packages/system/AuthSig/src/AuthSig.cpp:66-76 (the key types it names: secp256k1, P-256, P-384)", "rust/psibase/src/verifier.rs:45-47"],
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
        evidence: ["packages/system/VerifyFalcon/service/src/lib.rs:15", "packages/system/AuthSig/src/AuthSig.cpp:66-76"],
    },
    {
        id: "keys.format.change",
        under: "slot.panel",
        screen: "Security",
        item: "Keys panel: choosing another format: one confirming step (the key, from, to, that the passkey is asked for), then the row shows the new format and a new public key",
        class: "b",
        where: "auth-sig (its plugin and its panel page)",
        needs: "A new format is a NEW KEY of that format made from the same passkey (the type seed of that format), which replaces the public key on chain. The actions exist: the manager side is `setActive(active)`; the owner side is `requestOwnerChange(owner, active)` (it waits for the recovery partner or the wait, and the old owner key stays among the prior owners for its freeze window). The auth-sig client plugin \"changes nothing yet\": it needs both writes, at passkey freshness 0, the prompt being Home's (panel.prompts).",
        hooks: [],
        evidence: [`${AUTHSIG_HPP}:360-371 (setKeys, setActive, requestOwnerChange)`, `${AUTHSIG_API}:9-12 ("It changes nothing yet")`, `${AUTHSIG_HPP}:81-93 (PriorOwnerKey)`],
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
        evidence: [`${AUTHSIG_API}:38-39 (KeyInfo.ending)`, "packages/system/AuthSig/src/RAuthSig.cpp:287-293 (account(name))"],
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
        evidence: [`${AUTHSIG_API}:56-77 (Status)`, `${AUTHSIG_HPP}:375-379 (requestPartnerChange, requestDelays)`],
    },
    {
        id: "keys.state",
        under: "slot.panel",
        screen: "Security",
        item: "Keys panel (owner side): the state (normal, paused, frozen) and a change that is pending",
        class: "b",
        where: "auth-sig (its panel page)",
        needs: "`status(account)`: `state`, `until`, `pending`. HOW MANY SETS OF NEW KEYS WAIT (`recovery_requests`) IS NOT READ BY `status`: the member is an option, `status` answers none, and none is not 0, so the panel claims nothing of it; only an entry of `waiting` (what a recovery partner is told) has the count. The earlier owner keys (up to three, each with the end of its window) are in the record and not in `status`: the mock does not draw them.",
        hooks: [],
        evidence: [`${AUTHSIG_API}:56-77 (Status: state, until, pending; recovery_requests, an option: none from \`status\`, a count in an entry of \`waiting\`), 83-89 (status, waiting)`, `${AUTHSIG_HPP}:95-104 (AccountState: normal, paused, frozen)`],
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
        evidence: ["packages/user/Home/ui/src/main.ts (pageSession: the hello Home sends a page)", "packages/user/Vault/ui/src/passkey/held.ts:11-19 (what is kept, where, for how long)", "packages/user/Vault/ui/src/passkey/hints.ts:1-21", "packages/user/Vault/ui/src/passkey/labels.ts:21-28 (the notes a passkey carries)"],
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
        evidence: ["packages/system/MultiAuth/client-plugin/api/src/lib.rs:40-56 (Record), 238-257 (record, proposals_of, approve, propose_set_record)", `${MULTI_QUERY}:80-104`],
    },
    {
        id: "slot.page",
        screen: "Security",
        item: "The full-page control in the frame's title bar (an icon, with its label for a screen reader): the auth service's own page for this account",
        class: "h",
        where: "a page cannot ask where another app's page for an account is",
        needs: "Every role-aware auth plugin answers `page(account) -> path`, to the host only. To build: the host offers it to accounts' plugin (or the accounts plugin is allowed the call), and the link is `https://<service>.<root><path>`. Of the pages: auth-multi's takes the account (`#/<account>/people`), union-vote's too (`/?union=<account>`); auth-sig's is about the signed-in user only; auth-delg, auth-any, auth-none, auth-dyn have no page.",
        hooks: ["watchSlots"],
        evidence: ["packages/system/MultiAuth/plugin/wit/deps/supervisor-roles.wit:108-109 (page(account))", "packages/system/MultiAuth/plugin/src/lib.rs:190-193", "packages/system/AuthSig/plugin/src/lib.rs:486-488", "packages/system/AuthDelegate/plugin/src/lib.rs:211-214 (page(): /)", "packages/user/UnionVote/plugin/src/lib.rs:346-348"],
    },
    {
        id: "slot.unbacked",
        screen: "Security",
        item: "A service the producers do not stand behind: not embedded; a badge on its card and \"Open its page\"",
        class: "b",
        where: "accounts (asking auth-delg)",
        needs: "As panel.backed (who controls the service's account) and slot.page (the link).",
        hooks: ["watchSlots"],
        evidence: [`${DELG_QUERY}:24-25 (owner(account))`],
    },
    {
        id: "slot.nopanel",
        screen: "Security",
        item: "A service with no panel: its card and \"Open its page\"",
        class: "b",
        where: "accounts",
        needs: "As panel.address (a service with no `/panel.html` says nothing within the time limit) and slot.page.",
        hooks: ["watchSlots"],
        evidence: ["CMakeLists.txt:1625-1664 (auth-delg, auth-any, auth-none: no site)"],
    },
    {
        id: "slot.change",
        screen: "Security",
        item: "Change the owner / Change the manager: choose, then confirm",
        class: "c",
        where: SLOTS,
        needs: "The actions `setOwner` and `setManager` (owner.card), and the accounts plugin's write for each, at passkey freshness 0, guarded by accounts' own plugin. The nearest today: `setAuthServ` replaces the account's one auth service (its sender is the account; the new service must accept the account first), behind the old plugin's `set-auth-service`, which only the host may call.",
        hooks: ["changeSlot"],
        evidence: [ONE_SLOT, `${ACCOUNTS_HPP}:150-151 (setAuthServ)`, "packages/system/Accounts/plugin/accounts/src/interfaces/api.rs:13-25 (set-auth-service: for the host only)"],
    },
    {
        id: "slot.change.offered",
        screen: "Security",
        item: "The auth services the network offers, each a card with its description; only those the producers stand behind",
        class: "c",
        where: "a list of the auth services a network offers",
        needs: "Nothing lists them: the roles registry records which services answer `roleInfo`, the App Store has no kind for an auth service. Either a category in the App Store's listing (`category = \"auth\"`, set by `listIfReady`) or a table in accounts that an auth service adds itself to; then `backed` as panel.backed, and the description as slot.service.",
        hooks: ["watchAuthServices"],
        evidence: ["packages/system/Roles/service/src/lib.rs:112-126 (InformsTable: who answers roleInfo, not a directory)", `${STORE_QUERY}:323 (apps(category, search))`, "packages/system/Accounts/plugin/accounts/wit/world.wit:25 (admin.get-auth-services: reads the connected accounts' rows, no catalogue)"],
    },
    {
        id: "slot.change.unbacked",
        screen: "Security",
        item: "\"Show services the producers do not stand behind\": an explicit step, a warning, each marked",
        class: "c",
        where: "a list of the auth services a network offers",
        needs: "As slot.change.offered; the rule of the step is the one for key types that are not the network's own (#2554: by default only what the producers stand behind).",
        hooks: ["watchAuthServices"],
        evidence: ["rust/psibase/src/verifier.rs:38-47 (#2554: the verifiers allowed by default)"],
    },
    {
        id: "slot.change.account",
        screen: "Security",
        item: "\"Another account\": a name, put right as it is typed and looked up",
        class: "b",
        where: "accounts (asking profiles)",
        needs: "accounts plugin: `getAccount(name)` of its own service (is there such an account), and profiles `profile(name)` for the card. Giving the slot to it is class c (slot.change).",
        hooks: ["watchPerson"],
        evidence: [RACCOUNTS, `${PROFILES_API}:112 (profile)`],
    },
    {
        id: "slot.change.confirm",
        screen: "Security",
        item: "The confirming step: who or what takes the slot, for the owner the one warning (it can do anything, and cannot be taken back), and that the owner signs it with the passkey",
        class: "c",
        where: SLOTS,
        needs: "As slot.change. Where several own the account, the change is a proposal of the owner's auth service (auth-multi `propose…`), approved in its panel.",
        hooks: ["changeSlot"],
        evidence: [ONE_SLOT, "packages/system/MultiAuth/client-plugin/api/src/lib.rs:257 (propose_set_record: a change that waits for approvals)"],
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
        evidence: ["packages/system/Accounts/service-rs/src/lib.rs:254-270 (setAuthServ: the new service must accept the account)"],
    },
    {
        id: "slot.waiting",
        screen: "Security",
        item: "A change of the owner or the manager that waits for the other owners",
        class: "c",
        where: SLOTS,
        needs: "As slot.change.confirm: the owner's auth service says what waits for an account in words (auth-multi `proposalsOf(account)` has them); approving is in its panel.",
        hooks: ["watchSlots"],
        evidence: [`${MULTI_QUERY}:473-515 (record, proposalsOf, mayAct)`],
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
        evidence: ["packages/system/SetCode/src/RSetCode.cpp:71-79 (code(account): the code row or none)", "rust/psibase_broker/src/broker.rs:3185 (FRONT: setcode -> accounts)", `${LIVE} (services: not known)`],
    },
    {
        id: "services.listing",
        screen: "Services",
        item: "The App Store listing of the package: icon, name, publisher, the version installed, a short description",
        class: "c",
        where: "which installed package an account belongs to, and a listing that names its package",
        needs: "Name, line, icon and publisher exist: accounts plugin asking the App Store's `app(account)` (class b). The VERSION and the package do not join up: the store's `Card.version` is the id of the listed folder, not the package's version, and a listing names one account, not a package; the packages service keeps name, version, accounts and services per installed package but has no query from an account to its package (only `installed()`, all of them). To build: packages: an index and query `packageOf(account)`; appstore: the listing carries the package's name (or `app(account)` answers it by asking packages).",
        hooks: ["watchServices"],
        evidence: [`${STORE_QUERY}:400 (app(account))`, `${STORE_QUERY}:65-87 (Card: version is the folder's id)`, "packages/user/AppStore/service/src/lib.rs:142-160 (Listing: app, name, line, category, folder…: no package)", PACKAGES_HPP, "packages/user/Packages/src/RPackages.cpp:24-115 (installed, package(owner, name, version), packages: none by account)"],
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
        evidence: ["packages/user/AppStore/ui/src/app.tsx:1 (the front page and /app/<account>)", `${STORE_QUERY}:146-165 (apps, app, myApps, myCards…)`],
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
        evidence: [`${ACCOUNTS_API}:206 (choose_program)`, `${ACCOUNTS_API}:213 (replace_program)`, "packages/user/Supervisor/ui/src/host/host.ts:2435-2437 (pick_files, save_file: the host in a browser has no such service)", "packages/system/Accounts/cli-view/src/lib.rs:150 (the terminal view: choose_program)"],
    },
    {
        id: "services.none",
        screen: "Services",
        item: "An account that runs nothing: one sentence, and \"List your app in the App Store\"",
        class: "b",
        where: "accounts (asking setcode), and appstore (its page)",
        needs: "As services.status (to know it runs none). The App Store has no address that starts a listing for an account: its page to publish from (`myApps`) is reached from its front page.",
        hooks: ["watchServices", "links"],
        evidence: ["packages/system/SetCode/src/RSetCode.cpp:71-79", `${STORE_QUERY}:146-165 (myApps)`],
    },
    {
        id: "services.unlisted",
        screen: "Services",
        item: "A service that is in no listing: said so, with \"List it in the App Store\"",
        class: "b",
        where: "accounts (asking setcode and appstore)",
        needs: "accounts plugin: setcode `code(account)` answers a row and the App Store's `app(account)` answers none.",
        hooks: ["watchServices", "links"],
        evidence: ["packages/system/SetCode/src/RSetCode.cpp:71-79", `${STORE_QUERY}:400 (app(account): none where it is not listed)`],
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
            `${ACCOUNTS_API}:220 (live: the queries "requests" and "pageRequests", answered from what the plugin holds and pushed again when a decision is written)`,
            `${ACCOUNTS_API}:226 (answer_request: of either kind of request)`,
            "packages/system/Accounts/ui/src/queries/requests.graphql",
            "packages/system/Accounts/ui/src/queries/page-requests.graphql",
            "packages/system/Accounts/client-plugin/api/schema.graphql:16, 37 (request(id), pageRequest(id): the one request of an id, none where it does not wait)",
            "packages/system/Accounts/ui/src/queries/request.graphql (the approval page's one query)",
            "packages/system/Accounts/ui/approve.html, packages/system/Accounts/ui/src/approve.ts (the approval page; the sheet both pages draw is src/request-sheet.ts)",
            `${ACCOUNTS_API}:108-116 (the question's words are the plugin's: "replace the program of")`,
            `${ACCOUNTS_API}:121-151 (and about pages: "publish the pages of", "take down the pages of", which has no "always")`,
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
            `${ACCOUNTS_API}:220 (live: the queries "trusted" and "trustedPages": the apps trusted to publish pages are a list of their own)`,
            `${ACCOUNTS_API}:229 (distrust)`,
            `${ACCOUNTS_API}:250 (distrust_entry: the row's kind is handed back)`,
            "packages/system/Accounts/ui/src/queries/trusted.graphql",
            "packages/system/Accounts/ui/src/queries/trusted-pages.graphql",
            "packages/system/Accounts/client-plugin/src/lib.rs:42-112 (the rows are the accounts plugin's own: Asked, Trusted, AskedEntry, TrustedEntry)",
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
    lines.push("## Every item, by screen", "", "| Screen | Item | Class | Needs | Hooks | Evidence |", "|---|---|---|---|---|---|");
    for (const row of SPEC)
        lines.push(`| ${row.screen} | ${cell(row.item)} (\`${row.id}\`${row.under ? `, requirement of \`${row.under}\`` : ""}) | ${row.class}: ${cell(markWords(row))} | ${cell(row.needs)} | ${row.hooks.map((hook) => `\`${hook}\``).join(", ")} | ${row.evidence.map(cell).join("; ")} |`);
    lines.push("");
    return lines.join("\n");
};
