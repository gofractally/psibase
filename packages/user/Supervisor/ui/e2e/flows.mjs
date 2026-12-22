// EVERY WAY IN AND OUT OF AN ACCOUNT, walked as a person walks it, with the
// page loads counted (gofractally/psibase#2376).
//
// The other suites each prove one thing about a round of signing in. This
// one enumerates the rounds: where a visitor starts, what their browser
// already knows, and what they choose. It walks each in a real browser and
// holds each to five things:
//
//   ROUTE     every top-level document that was loaded, in order, and how
//             many: from the visitor's first action to resting on the page
//             they were on their way to. A reload is a load; an answer that
//             only redirects is shown in the route and not counted.
//             A WINDOW THE APP'S PAGE OPENS (the supervisor's switching page,
//             for a switch among the app's accounts: gofractally/
//             psibase#2390) is counted BY ITSELF, as `window`: `loads` are
//             the loads of the visitor's own tab, which for such a switch
//             is none, and `window` the documents loaded in the window
//             that was opened.
//             THE VAULT'S WINDOW OF A SIGN-UP (gofractally/psibase#2532) is
//             not such a window: the invite's page opens it for the
//             passkey, and THE VISITOR GOES ON IN IT (it ends in Home, signed
//             in; the invite's page stays behind and says the account is
//             made). From there it is the visitor's tab: its loads are
//             counted with `loads`, in order, the first of them marked
//             `[window]` in the route; so is a vault's window that closed
//             having made no passkey.
//   ASKED     how often the passkey was asked for, how many presses the
//             visitor made on pages that are not where they were going (the
//             sign-in page, the provider's form, the vault's question), and
//             how often the vault's own page stopped and asked.
//   END       the session the app's host has, WHAT THE PAGE SHOWS, and both
//             again after a reload.
//   BACK      the browser's Back, once and twice: where it rests and what
//             is shown there. The page from before the round and the
//             provider's own page are places to rest. A sign-in, vault or
//             entering page in the middle of a round, a question, a failure
//             or a round that starts again by itself are not.
//   MINIMUM   the number of loads the design needs for the round, with the
//             reason in a line, held as an upper bound: a change that adds a
//             hop fails here.
//
// A flow that fails does not end the run: it is noted, the next one is
// walked, and the run ends with a table of all of them and a non-zero exit
// if any failed.
//
//   as any browser (the vault's frames see the vault's own storage):
//     PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=<ca.pem> node flows.mjs <port>
//   as Safari (every framed origin's storage kept apart under each site):
//     VAULT_PARTITIONED=1 FRAMES_PARTITIONED=1 node --import <dir>/partitioned.mjs flows.mjs <port>
//     (Vault/e2e/partitioned.mjs. NOT with VAULT_APPROVE: this suite presses
//     the vault's question itself, and fails a flow where one is put that
//     the table does not expect.)
//
//   FLOWS=<id>,<id>   walks only those (a flow that needs a signed-in
//                     browser makes itself one). `targets`: the pages
//                     that are asked for and not built (see TARGETS).
//   FLOWS_ADDRESSES=1 prints each load's address in full.
//   FLOWS_JSON=<file> writes what was found, for a report.
//
// Needs the wallet, the home page and Home installed. The Bitcoin app's flows are walked where that app is installed,
// and say that they were not where it is not (`needs` in the table).
//
// AN APP IS USED IN HOME (gofractally/psibase#2892). A tab sent to the wallet's own address ends in Home, with the
// wallet's page in Home's frame (`home.<network>/@<wallet>/<path>`): the wallet's own document, at the top of a tab,
// draws nothing and puts Home in its place. So "the wallet" a flow rests on is HOME SHOWING THE WALLET; the account
// menu is HOME'S ACCOUNT PANEL (the wallet's page has no menu there); and the wallet's page acts for whoever Home is
// entered as. THE WALLET'S HOST STILL HAS A SESSION OF ITS OWN, which the node asks for before it serves the wallet's
// document to a tab: a visitor who types the wallet's address passes that round first (E S L R A) and is handed to
// Home after it (O). An app's page wherever it is: Home's own helper for a walk, ../../../Home/ui/e2e/in-home.mjs,
// read from its place in the tree.
// Three flows need a sign-in provider with a page of its own (#login,
// #approve), and three a page that is not on the network (OUTSIDE_PAGE):
// where the chain has only the development provider, or nothing answers at
// OUTSIDE_PAGE, those are NOT WALKED and say why (`needs` in the table).
//
// EVERY SIGN-UP HERE IS signin-lib.mjs's (`carryOn`, `openVault`,
// `toNameScreen`'s selectors): the sign-up service's first page, its
// provider, the invite's own page where the name is chosen, the vault's
// window where the passkey is made, Home. This file has no walk of its own
// through those pages; it adds the counting (`signUpFrom`, `adopt`).
import fs from "node:fs";

import { appIn } from "../../../Home/ui/e2e/in-home.mjs";
import { HOW, NAME_FORM, PROVIDER, S, SIGN_IN, T, browser, carryOn, openVault, person, rand, root, sessionSub, shots, wallet, welcome } from "./signin-lib.mjs";

if (process.env.VAULT_APPROVE === "1") {
    console.error("flows.mjs presses the vault's question itself: run it without VAULT_APPROVE");
    process.exit(2);
}
const SAFARI = process.env.VAULT_PARTITIONED === "1" && process.env.FRAMES_PARTITIONED === "1";
const MODE = SAFARI ? "safari" : "normal";
/** A pair `[as any browser, as Safari]`, or one value for both. */
const mode = (v) => (Array.isArray(v) ? v[SAFARI ? 1 : 0] : v);
const home = "www";
/** Home: the app a sign-up ends in (`home.<network>`). Not the public home page, which is `www`. */
const homeApp = "home";
const WALLET = `${S}://${wallet}.${root}`;
/**
 * A PAGE AT THE WALLET'S OWN ORIGIN THAT IS NO PAGE OF THE WALLET'S: a line of JSON the node serves at every app's
 * origin, with no script. Where a flow needs the wallet's plugin in a tab of its own, the library is loaded there
 * (as client-host.mjs does for every page of its own). Not `/approve.html`, as it was: the wallet's question sheet,
 * like every page of the wallet's, starts nothing at the top of a tab and sends the tab to Home (gofractally/psibase#2892).
 */
const WALLET_BARE = `${WALLET}/common/chainid`;
/** The Bitcoin app: another app on the account library. Its account is `btc`. */
const bitcoin = process.env.BITCOIN_APP ?? "btc";
const BITCOIN = `${S}://${bitcoin}.${root}`;
/**
 * THE APPS THAT ARE USED IN HOME (gofractally/psibase#2892), of those this file opens: a tab sent to such an app's own
 * address ends at `home.<network>/@<app>/<path>`, with the app's page in Home's frame.
 */
const IN_HOME = new Set([wallet, bitcoin]);
const HOME = `${S}://${home}.${root}`;
const ROOT = `${S}://${root}`;
const DEEP = "/issuer";
/** A page that is not on this network: the stand-in provider's own. */
const OUTSIDE = process.env.OUTSIDE_PAGE ?? "http://127.0.0.1:9911/";

// ---------------------------------------------------------------- the table
//
// start   a  the wallet's own address, typed (an app that is not public); a round that enters the wallet ends in Home,
//            which shows the wallet
//         b  the public home page: its "Sign in" / "Create your account"
//         c  the network's own host
//         d  Home's account panel, with the wallet open in Home: another account ("Log in to another account", or one
//            the panel lists)
//         e  Home's account panel: Sign out
//         f  a page inside the wallet, by its own address (the path has to survive the round and the hand-over to Home)
//         g  the home page, opened by a browser that is signed in elsewhere
//         m  Home's account panel: Account & keys
//         x  a second tab at an app's own origin, left open while the first one switches account
// state   1  the browser knows nothing
//         2  signed in on this browser; this app was never entered
//         3  signed in; the app was entered before and its session is gone
//         4  the app has a session
//         5  signed out of this browser after having had an account (the
//            passkey is still on the device)
// max     loads of the visitor's tab, [as any browser, as Safari]; `why` says what they are.
// needs   what the chain under test must have for the flow to be walked at all: "provider-page" (a sign-in provider
//         with a page of its own), "outside" (a page that is not on this network, at OUTSIDE_PAGE). Without it the
//         flow is not walked and the table says "skip", with the reason. "bitcoin": the Bitcoin app, which is not in the
//         network's default packages (the walk is told its account: BITCOIN_APP).
// window  loads in a window the app's page opened (the switching page), where a flow has one: counted apart from `max`.
// passkey / presses / asked: as above; `asked` is the vault's own question.
//
// The parts of a round, named in `why`:
//   E   the app's entering page, which gets the request the app's keys are sealed to (#2380)
//   S   the sign-in page
//   H   the sign-up service's first page: the ways it offers, and what its invite carries
//   P   the provider's page (the development provider has none: a round by it is one load shorter)
//   Y   the sign-up service's `/ready` page: the provider answered, the invite is asked for, and the page puts the
//       invite's own page in its place
//   I   the invite's own page (`invite.<network>/i/<id>#<secret>`): the name is chosen, "Create passkey"
//   K   the vault's passkey page (a passkey is made, or used, on the vault's own origin). FOR A SIGN-UP IT IS IN A
//       WINDOW the invite's page opens, written [K: the visitor goes on in that window, and the invite's page stays
//       behind in the tab
//   O   Home (`home.<network>`), where a sign-up ends: its welcome, as the new account. And where a tab sent to the
//       wallet's own address ends, with the wallet's page in Home's frame: A O (the wallet's own document, which draws
//       nothing, and Home in its place)
//   G   the vault's page that gives the app's pages their keys (Safari only, and only where they
//       have to be fetched: where the app's pages hold the account's keys already, entering the
//       app as that account goes S L R A as in any browser, with a signed statement of who in
//       the place of the keys, and the vault's page is not visited and asks nothing)
//   W   the supervisor's switching page: an app is switched to another of the accounts it has been entered as (#2390).
//       In a window of its own (`window` in the table) the app's tab loads nothing; W in a route is that page visited
//       in the tab itself, where the browser gave no window
//   L   the sign-in page (or the switching page) loaded once more to post the session in place of itself (last-step.ts);
//       not where the round comes back from G: that return is a fresh load and posts at once
//   R   the return: the session is posted to the app's host (its entering page, or /common/accept-session), which the node answers with a page
//   A   the app
//
// EVERY NEW ACCOUNT ENTERS BY AN INVITE (#2532), AND A SIGN-UP ENDS IN HOME. The sign-in page only sends the visitor to
// the sign-up service (H), whose provider (P) vouches for them; the service makes an invite (Y) and the visitor is on
// the invite's own page (I), as anyone with an invite's link is. Its "Create passkey" opens the vault's window ([K),
// which makes the passkey and the keys, tells the invite's page the public keys, waits for the account (the invite's
// page sends the creating transaction) and goes on to Home's entering page (E) and Home (O): E S H P Y I [K E O.
// THE APP AND THE PAGE THE VISITOR BEGAN AT ARE NOT CARRIED THROUGH THE INVITE: the sign-up service is told them
// (`/?app=&path=`, for its "Not now") and nothing after it is. What was held before #2532, and is still wanted, is in
// TARGETS (`t-signup-ends-in-app`, `t-new-account-from-app`); the rows here say what happens today.
const FLOWS = [
    // ---- a visitor the browser does not know
    { id: "a1-signup", start: "a", state: 1, choice: "sign up through the provider", end: "Home, as the new account, in the vault's window, SHOWING THE WALLET, where the round began (the sign-up service is told the app and the page, and Home opens them); the wallet's own host is entered by nobody", max: 9, why: "E S H P Y I [K E O (the development provider has no page: 8)", passkey: 1, presses: 4, asked: 0 },
    { id: "a1-signup-at-vault", start: "a", state: 1, choice: "sign up through the provider; what the sign-up service's page, the invite's page, the vault's window and Home's entering page show on the way", end: "Home, as the new account", max: 9, why: "as a1-signup", passkey: 1, presses: 4, asked: 0 },
    { id: "f1-signup-deep", start: "f", state: 1, choice: "sign up through the provider", end: "Home, as the new account, SHOWING THE PAGE OF THE WALLET THAT WAS ASKED FOR (the sign-up service is told it, and Home opens it)", max: 9, why: "as a1-signup; the path rides with the sign-up service's word to Home", passkey: 1, presses: 4, asked: 0 },
    { id: "a1-name-taken", start: "a", state: 1, choice: "sign up; the first name typed is taken", end: "Home, as the second name", max: 9, why: "as a1-signup: a taken name is said on the invite's page, beside the name, and no window is opened for it", passkey: 1, presses: 4, asked: 0 },
    { id: "a1-passkey-cancelled", start: "a", state: 1, choice: "sign up; the passkey prompt is cancelled once, then made", end: "the invite's page again, which says the passkey was not made, with the name still there; and then Home", max: 10, why: "as a1-signup, and [K once more: the window whose prompt was cancelled, which closes itself", passkey: 2, presses: 5, asked: 0 },
    { id: "a1-provider-has-account", needs: "provider-page", start: "a", state: 1, choice: "the provider identity already has an account", end: "the sign-up service's first page, which says so; nobody is signed in and no invite was made", max: 5, why: "E S H P, and H again: the sign-up service's first page says so", passkey: 0, presses: 3, asked: 0 },
    { id: "a1-not-now", start: "a", state: 1, choice: "\"Create an account\", then \"Not now\" on the sign-up service's first page (the invite's page, once there is an invite, has no such way out)", end: "the sign-in page's first screen, on the way back into the wallet; nobody is signed in", max: 3, why: "H, and the wallet again, which asks who the visitor is: E S", passkey: 0, presses: 2, asked: 0 },
    { id: "a1-other-browser", needs: "provider-page", start: "a", state: 1, choice: "sign up; the provider's page is finished in ANOTHER browser, which the sign-up service refuses; then in this one", end: "Home, as the new account; the other browser is on the sign-up service's first page, told why, with no invite", max: 9, why: "as a1-signup", passkey: 1, presses: 4, asked: 0 },
    { id: "y4-host-learns-only-the-chosen", needs: "bitcoin", start: "the Bitcoin app's own address, typed; its host was never entered on this browser", state: 4, choice: "of two accounts on this browser, the one that is NOT whose session the sign-in pages act under", end: "Home, showing the Bitcoin app, whose own host is the chosen account's and was sent nothing that names the other", max: [6, 9], why: ["E S L R A O", "E S K S G S R A O at most: the keys have to be fetched"], passkey: [0, 1], presses: [1, 2], asked: [0, 1] },
    { id: "s4-passkey-not-replaced-by-a-link", start: "an address of the vault's passkey page, reached by a bare navigation (any page can send a visitor there): to make a passkey, to make one as a sign-up by an invite, to use one, and to show the signing key", state: 4, choice: "none: the browser's passkey dialog would be the only question", end: "the account's passkey is the one it was; no passkey was made or used; no key is shown and no handle goes back to the sign-in page; the page says why", max: 4, why: "the vault's page, each time", passkey: 0, presses: 0, asked: 0 },
    { id: "s5-passkey-address-swapped", start: "a", state: 5, choice: "log in by typing the name; on the way to the vault's passkey page the address is swapped for one that differs in a flag (its way back names another app)", end: "the vault's page uses no passkey for the swapped address and says why; nobody is signed in to either app", max: 3, why: "E S, and the vault's page, which rests", passkey: 0, presses: 1, asked: 0 },
    { id: "f4-sign-in-pages-not-framed", start: "the wallet's page as Home shows it, and a page at the wallet's origin at the top of a tab, each framing the supervisor's sign-in, switching and prompt pages as any app's page could", state: 4, choice: "none", end: "none of them is shown in a frame of either; the frames an app's page at the top of a tab needs (the host frame) still are", max: 0, why: "nothing loads in the tab", passkey: 0, presses: 0, asked: 0 },
    { id: "e4-logged-out-is-not-re-entered-by-an-address", start: "the sign-in page's address that switches an app to an account, written by anyone (the app itself can)", state: "3: the visitor logged out of the wallet", choice: "none is made: the visitor is asked", end: "the accounts to choose from; the wallet has no session", max: 1, why: "the sign-in page, which asks", passkey: 0, presses: 0, asked: 0 },
    { id: "x4-app-does-not-enter-itself-by-a-plugin-call", start: "the wallet's page as Home shows it, and a page at the wallet's origin at the top of a tab, each calling the supervisor's plugins as any app's page can", state: 4, choice: "none: host:login api.login(<another account the wallet was entered as>)", end: "the call is refused each time, by the rule for who may call it (a name that is no function there is refused in other words); the wallet's host and Home are still entered as the accounts they were, and Home shows what it did", max: 0, why: "nothing loads", passkey: 0, presses: 0, asked: 0 },
    { id: "x4-relogin-address-chooses-nothing", start: "the sign-in page's address with `relogin=<another of this browser's accounts>`, written by anyone", state: 4, choice: "none", end: "Home, showing the wallet, whose host is still entered as the account it was; no passkey was asked for", max: 5, why: "S L R A O at most: the sign-in page goes on as for any visit", passkey: 0, presses: 0, asked: 0 },
    { id: "e4-not-logged-out-by-an-address", needs: "outside", start: "the sign-in page's address that logs an app out, reached from another site", state: 4, choice: "none; then \"Log out\" on the question", end: "the sign-in page asks \"Log out of <the wallet>?\" and the wallet is still the account's; on the press, nobody is signed in to the wallet", max: 2, why: "the other site's page, then the sign-in page, which asks", passkey: 0, presses: 0, asked: 0 },
    { id: "e4-not-logged-out-by-a-return-mark", needs: "outside", start: "the sign-in page's address as the vault's page writes it when it gave nothing (`vg=1&vg_error=...`), reached from another site: this tab was not on its way anywhere", state: 4, choice: "none", end: "the wallet is still the account's, each time", max: 10, why: "the other site's page and the sign-in page, which goes on as for any visit (S L R A), twice", passkey: 0, presses: 0, asked: 0 },
    { id: "s4-address-text-is-not-said", start: "the sign-in page's address with a sentence where an account's name goes (`failed=`, and `intent=recover&account=`), written by anyone", state: 4, choice: "none", end: "the sentence is nowhere on the page; no passkey is asked for", max: 4, why: "the sign-in page, each time", passkey: 0, presses: 0, asked: 0 },
    { id: "s4-takeover-address-asks-nothing", start: "the sign-in page's addresses that get an account back for this passkey and that change an imported key to it (`intent=recover&account=`, `intent=import&convert=1&account=`), written by anyone, for an app the account never entered", state: 4, choice: "none", end: "no passkey is asked for and the app is not entered: the page asks for the account's name, as for anyone", max: 2, why: "the sign-in page, each time", passkey: 0, presses: 0, asked: 0 },
    { id: "x4-fast-switch-is-the-apps-own", start: "a page of ANOTHER app, on which the visitor presses a link to the switching page's address for the wallet, with \"Don't ask again\" set for the wallet", state: 4, choice: "none on the switching page", end: "the switching page asks, although the box is set: the wallet did not ask for this switch; the wallet is entered as before", max: 2, why: "the other app's page, W", passkey: 0, presses: 1, asked: 0 },
    { id: "x4-relogin-of-the-same-account-says-nothing", start: "the sign-in page's address with `relogin=<the account the wallet's host is entered as>`, with and without `why=replaced`, written by anyone (the wallet's own page can)", state: 4, choice: "none", end: "nothing is said of keys replaced on another device and no passkey is asked for; the wallet's host is still the account's", max: [10, 14], why: ["S L R A O at most, twice", "S E S L R A O at most, twice: an address written by hand carries no request of the vault's frame"], passkey: 0, presses: 0, asked: 0 },
    { id: "s5-two-tabs-to-the-passkey", start: "a, in two tabs of one browser", state: 5, choice: "log in by name in both; both are on their way to the vault's passkey page at once", end: "each tab's visit to the passkey page is the one its sign-in page asked for: neither is told there is nothing to do, and the first logs in", max: 16, why: "E S K S L R A O and Home's own round (S L R O) in the first tab, E S K in the second", passkey: 1, presses: 1, asked: 0 },
    { id: "s5-grant-address-asks-first", start: "the address of the vault's page that gives an app's pages their keys, reached by a bare navigation, for an account whose vault is not open in this browser", state: 5, choice: "\"Not now\"", end: "the page asks before any passkey is used; declined, nothing was used and nobody is signed in", max: 3, why: "the vault's page, and the sign-in page it goes back to", passkey: 0, presses: 1, asked: 0 },
    { id: "e4-sign-out-visits-no-address", start: "e", state: 4, choice: "none", end: "Home's own first page for nobody; nobody is signed in to Home or to the wallet's host, and NO ADDRESS OF THE SIGN-IN PAGE WAS VISITED for it: Home's page asked the supervisor's frame under it, and the tab never left Home", max: 1, why: "Home's own page, loaded once more as nobody's", passkey: 0, presses: 0, asked: 0 },
    { id: "s1-forged-via-comes-to-rest", start: "the sign-in page's address with `via=enter` and a request, written by anyone: no entering page sent the visitor", state: 1, choice: "\"Create an account\"", end: "the sign-up service's first page, by the wallet's entering page, once", max: 3, why: "S (the forged address), E (once, for the one-time key), H", passkey: 0, presses: 1, asked: 0 },
    { id: "b1-signin-button", start: "b", state: 1, choice: "\"Sign in\", then sign up through the provider", end: "Home, as the new account (the front page, opened after that, has the account's mark and no session)", max: 9, why: "S E H P Y I [K E O (the development provider has no page: 8). The home page asks the vault's frame for the request as its button is pressed, and the round still goes by the home page's entering page (E) between the sign-in page and the sign-up service, as measured: before #2532 this row was S H P N K E A, with no such visit", passkey: 1, presses: 4, asked: 0 },
    { id: "c1-create-button", start: "c", state: 1, choice: "\"Create your account\", then sign up through the provider", end: "Home, as the new account", max: 10, why: "the home page itself, then as b1-signin-button", passkey: 1, presses: 4, asked: 0 },
    // ---- signed in on this browser
    { id: "a4-open", start: "a", state: 4, choice: "none", end: "Home, showing the wallet", max: 2, why: "A O: the wallet's own document, which draws nothing, and Home in its place", passkey: 0, presses: 0, asked: 0 },
    { id: "b4-open", start: "b", state: 4, choice: "none", end: "the front page, with the account's mark; its host has no session", max: 1, why: "A", passkey: 0, presses: 0, asked: 0 },
    { id: "a2-open", start: "a", state: 2, choice: "none: the wallet's host is entered as whoever is signed in", end: "Home, showing the wallet, as the account", max: [6, 7], why: ["E S L R A O", "E S G S R A O: nobody pressed on the sign-in page, so the vault's page asks"], passkey: 0, presses: [0, 1], asked: [0, 1] },
    { id: "g2-home-quiet", start: "g", state: 2, choice: "none", end: "the front page, with no question: it begins no round of signing in", max: 1, why: "A", passkey: 0, presses: 0, asked: 0 },
    { id: "a3-declined", start: "a", state: "3, and the browser has cleared what the vault's frame kept under the wallet's pages", only: "safari", choice: "\"Not now\" to the vault's question", end: "the accounts; nobody is signed in to the wallet", max: 5, why: "E S G S, and S once more for the accounts (the keys have to be fetched, and nobody pressed: the vault's page asks)", passkey: 0, presses: 1, asked: 1 },
    { id: "b2-signin-button", start: "b", state: 2, only: "safari", choice: "\"Sign in\" on the public home page", end: "Home, as the account", max: 5, why: "S G S R A, and the vault's page asks", passkey: 0, presses: 1, asked: 1 },
    // ---- from Home's account panel, with the wallet open in Home
    { id: "d4-chooser-back", start: "d", state: 4, choice: "none: the browser's Back from the accounts", end: "Home, showing the wallet, as before", max: 2, why: "S, and Home again", passkey: 0, presses: 0, asked: 0 },
    { id: "d4-continue-same", start: "d", state: 4, choice: "\"Continue as\" the account Home already has", end: "Home, showing the wallet, as the same account", max: 4, why: ["S L R A", "S L R A: Home's page asks the vault's frame for the request as the panel's item is pressed (common-lib `account`), so the round does not go by the entering page for it; Home's pages hold the account's keys, so the vault's page is not visited"], passkey: 0, presses: 1, asked: 0 },
    { id: "d4-new-provider", start: "d", state: 4, choice: "\"New account: Continue with <provider>\"", end: "Home, as the new account, showing the wallet (which is the new account's there, as every app in Home is)", max: 9, why: "S E H P Y I [K E O (the development provider has no page: 8); E is Home's entering page, gone by between the accounts and the sign-up service, as measured", passkey: 1, presses: 4, asked: 0 },
    { id: "d4-switch-listed", start: "d", state: 4, choice: "another account, from the list in Home's account panel; the switching page opens in a window of its own and asks (for Home), the visitor ticks \"Don't ask again\" and presses \"Switch to\"", end: "Home's page, never loaded again, as that account, and the wallet's page in it too; a transfer sent then is that account's", max: 0, window: 1, why: "no load of the tab: the switching page is in a window of its own, and tells the frames under Home's page itself", passkey: 0, presses: 1, asked: 0 },
    { id: "d4-switch-fast", start: "d", state: 4, choice: "the other account from the panel's list, with \"Don't ask again\" set for Home", end: "Home's page, never loaded again, as that account, with no question: the window says \"Switching to ...\" and closes", max: 0, window: 1, why: "as d4-switch-listed, and the window goes on by itself", passkey: 0, presses: 0, asked: 0 },
    { id: "d4-switch-blocked", start: "d", state: 4, choice: "the same, in a browser that gives Home's page no window (`window.open` answers nothing)", end: "Home, showing the wallet, as that account, by the switching page in the tab itself", max: [2, 4], window: 0, why: ["W A", "W L R A: the entering page hands the statement to the vault's frame"], passkey: 0, presses: 0, asked: 0 },
    { id: "d4-switch-old-address", start: "d", state: 4, choice: "the page's own script navigates the tab to the sign-in page's address for a switch (`sign-in.html?step=account&switch=<name>`, for Home), with \"Don't ask again\" set; the visitor presses \"Switch to\"", end: "the switching page's question, where the sign-in page used to switch with none; then Home, showing the wallet, as that account", max: [3, 8], why: ["S W A", "S W, then S E S L R A: an address written by hand carries no request of the vault's frame, so the round goes by Home's entering page for one (the library's own visits carry it: S W L R A)"], passkey: 0, presses: 1, asked: 0 },
    { id: "d4-switch-by-script", start: "d", state: 4, choice: "the page's own script navigates the tab to the switching page (nobody pressed), with \"Don't ask again\" set; the visitor presses \"Stay as\"", end: "the question, although the box is set; then Home, showing the wallet, as before, and the same address asks again", max: 2, why: "W, and Home again", passkey: 0, presses: 1, asked: 0 },
    { id: "m4-fast-switching", start: "m", state: 4, choice: "\"Fast account switching\" on the accounts' page (in Home's frame): Home is listed; \"Turn off\"; the browser's Back, and another account from the panel's list", end: "the question again, in the switching page's window; then Home, showing the wallet, as that account", max: 0, window: 1, why: "the accounts' page is in Home's frame and the switching page in a window of its own: the tab loads nothing", passkey: 0, presses: 2, asked: 0 },
    { id: "d4-switch-closed", start: "d", state: 4, choice: "another account from the panel's list; the visitor closes the window that asks, and then switches after all", end: "nothing changed by the window that was closed; then Home's page, never loaded again, as that account", max: 0, window: 2, why: "two windows, one load each; the tab loads nothing", passkey: 0, presses: 1, asked: 0 },
    { id: "d4-switch-back", start: "d", state: 4, choice: "back again: \"Continue as\" the other account on the sign-in page", end: "Home, showing the wallet, as the other account", max: 4, why: ["S L R A", "S L R A: as d4-switch-listed"], passkey: 0, presses: 1, asked: 0 },
    { id: "x4-stale-tab-call", start: "x", state: 4, choice: "the tab left open (a page at the wallet's origin, which was told the account the wallet's host had) calls the app's plugin as that account (`account.call`), after the wallet's host was switched in the other tab", end: "refused, and nothing done: the tab is told who is signed in now", max: 0, why: "no load: the call is refused where it is made, by the supervisor's frame", passkey: 0, presses: 0, asked: 0 },
    { id: "x4-other-tab-follows", start: "x", state: 4, choice: "a second tab left open, Home showing the wallet's Send page as the first account with a transfer filled in; the first tab switches Home to the other account, and nobody touches the second", end: "the tab left open shows Home and the wallet as the other account by itself, without the transfer that was filled in as the first; a transfer sent there then is the other account's, and the first sent nothing", max: 0, why: "no load: the supervisor's frame under Home's page tells it of the change, and Home draws itself again", passkey: 0, presses: 0, asked: 0 },
    { id: "x4-accounts-listed", start: "x", state: 4, choice: "a page at the wallet's origin reads the accounts it may list to switch to (`account.accounts`), in a browser that also has an account the wallet's host was never entered as", end: "exactly the accounts the wallet's host has been entered as; not the one that only entered Home", max: 0, why: "no load: the supervisor's frame under the page answers, from its own record of the wallet's accounts or (as Safari) from the vault's frame beside it", passkey: 0, presses: 0, asked: 0 },
    { id: "x4-window-hostile", start: "x", state: 4, choice: "pages that open the switching page's window by themselves, with \"Don't ask again\" set for the wallet: a page of another app, and a page that is not on this network, each for the wallet; and a page at the wallet's own origin, for an account its host was never entered as", end: "refused each time: no question, nothing switched", max: 0, why: "no load of the wallet, and no switch", passkey: 0, presses: 1, asked: 0 },
    { id: "m4-accounts-and-keys", start: "m", state: 4, choice: "none: the browser's Back from the accounts' page", end: "Home, showing the wallet, as before", max: 0, why: "the accounts' page is shown in Home's own frame, as an app's page is (`/@supervisor/`): the tab loads nothing for it, nor on the way back", passkey: 0, presses: 0, asked: 0 },
    { id: "f3-open-deep", start: "f", state: 3, choice: "none", end: "Home, showing the page of the wallet that was asked for, as the account", max: 6, why: "E S L R A O (as Safari too: the wallet's pages hold the account's keys, and the vault's page is not visited)", passkey: 0, presses: 0, asked: 0 },
    { id: "e4-sign-out", start: "e", state: 4, choice: "none", end: "Home's own first page for nobody (\"Sign in to open your apps\"); the account is out of EVERY app on this browser: nobody is signed in to Home or to the wallet's host", max: 1, why: "Home's own page, loaded once more as nobody's: the supervisor's frame under Home's page signs out, with no visit", passkey: 0, presses: 0, asked: 0 },
    { id: "a-after-sign-out-open", start: "a", state: "signed out by Home's panel", choice: "none", end: "the accounts, which offer \"Log in as\" the account: not signed back in", max: 2, why: "E S", passkey: 0, presses: 0, asked: 0 },
    { id: "a-after-sign-out-log-in", start: "a", state: "signed out by Home's panel", choice: "\"Log in as\" the account, on the accounts", end: "the wallet's own host is the account's, and the wallet's page in Home names it: the way back from \"Sign out\" is the passkey. HOME ITSELF IS STILL NOBODY'S (gofractally/psibase#2923; held as it is today, and noted)", max: 6, why: "K S L R A O at most: the passkey on the vault's page, and the round's end as for any log-in", passkey: 1, presses: 1, asked: 0 },
    { id: "a-after-sign-out-not-now", start: "a", state: "signed out by Home's panel", choice: "\"Not now\", on the accounts", end: "the public home page, as a visitor has it", max: 5, why: "the home page, and what g2-home-quiet does from there", passkey: 0, presses: 1, asked: 0 },
    // ---- another app that is used in Home: the Bitcoin app (`needs: "bitcoin"`: it is not in the network's default packages)
    { id: "w4-bitcoin-switch", needs: "bitcoin", start: "Home's account panel, with the Bitcoin app open in Home", state: 4, choice: "another account, from the panel's own list; the switching page asks, in a window of its own", end: "Home's page, never loaded again, as that account, showing the Bitcoin app", max: 0, window: 1, why: "as d4-switch-listed", passkey: 0, presses: 1, asked: 0 },
    { id: "w4-bitcoin-sign-out", needs: "bitcoin", start: "Home's account panel: Sign out, with the Bitcoin app open in Home", state: 4, choice: "none", end: "Home's own first page for nobody; nobody is signed in to Home or to the Bitcoin app's own host; no address of the sign-in page was visited", max: 1, why: "as e4-sign-out", passkey: 0, presses: 0, asked: 0 },
    // ---- signed out of this browser; the passkey is still on the device
    { id: "a5-login", start: "a", state: 5, choice: "log in by typing the name", end: "Home, showing the wallet, as the account", max: [12, 13], why: ["E S K S L R A O for the wallet's own host, and then Home, which is nobody's when the tab is handed to it, signs itself in by a round of its own with no press: S L R O (as measured)", "E S K S G S R A O, and Home's own round: S L R O"], passkey: 1, presses: 1, asked: 0 },
    { id: "c5-login", start: "c", state: 5, choice: "\"Sign in\" on the home page, then the name", end: "Home, as the account", max: [8, 9], why: ["A, and A once more (begun as the home page on the last visit's word, it loads itself anew as the landing page), S K S L R A", "A A S K S G S R A"], passkey: 1, presses: 1, asked: 0 },
    { id: "a5-login-cancelled", start: "a", state: 5, choice: "log in by name; the passkey prompt is cancelled once, then used", end: "the first screen, which says no passkey was used, and then Home, showing the wallet", max: [14, 15], why: "as a5-login, and K S once more for the prompt that was cancelled", passkey: 2, presses: 2, asked: 0 },
    { id: "d5-login-another", start: "d", state: "4, and the visitor has another account that this browser does not list (its passkey is on the device)", choice: "the accounts' \"Log in to another account\", then that account's name", end: "Home, as the account that was typed, showing the wallet (which is that account's there); the accounts then list both", max: [7, 8], why: ["S S K S L R O: the accounts, the log-in screen in their place, the passkey on the vault's page, and the round's end in Home as for any typed log-in", "S S K S G S R O: Home's pages do not hold that account's keys, so the vault's page gives them; the request came with the visitor from Home's page"], passkey: 1, presses: 2, asked: 0 },
];

// ------------------------------------------------------------- the targets
//
// PAGES THE OWNER HAS ASKED FOR THAT ARE NOT BUILT (3 December 2026). Each
// row says what is wanted (`spec`); the suite walks what a visitor gets
// TODAY in its place and prints it beside, so the table shows the gap.
// These rows assert nothing and fail nothing. When a page is built, its
// row becomes a flow above, with an end and a minimum.
//
// The pattern wanted for every host:
//   www.<net>         a public landing page (pitch, featured apps, sign in /
//                     sign up); its links go to the PUBLIC landing pages of
//                     the apps listed; sign up goes to the supervisor.
//   supervisor.<net>  a public landing page that pitches signing in and up and
//                     outlines the process; signed in, the visitor's active
//                     sessions (account and app, grouped either way), logging
//                     out of one without going to the app, and usage.
//   <app>.<net>       a public landing page that introduces the app, with
//                     sign in / sign up; signed in, the app. /about is that
//                     public page even when signed in, reachable from the
//                     menu, with link-preview cards for sharing.
// And "sign out of this browser" is something a visitor should not have to
// think about: `t-sign-out-of-browser` notes where the control is met today.
const TARGETS = [
    { id: "t-www-out", who: "signed out", at: "www.<net>/", spec: "the public landing page: pitch, featured apps, sign in / sign up" },
    { id: "t-www-app-link", who: "signed out", at: "an app listed on www's landing page", spec: "the app's own PUBLIC landing page" },
    { id: "t-www-in", who: "signed in", at: "www.<net>/", spec: "(not said: today it is the visitor's home page)" },
    { id: "t-supervisor-out", who: "signed out", at: "supervisor.<net>/", spec: "a public landing page: the pitch for signing in and up, and the process in outline" },
    { id: "t-supervisor-in", who: "signed in", at: "supervisor.<net>/", spec: "the visitor's active sessions (account and app, grouped by either), log out of one from here, usage" },
    { id: "t-app-out", who: "signed out", at: "<app>.<net>/", spec: "a public landing page that introduces the app, with sign in / sign up" },
    { id: "t-app-about-out", who: "signed out", at: "<app>.<net>/about", spec: "the app's public page, with link-preview cards (Open Graph / Twitter)" },
    { id: "t-app-about-in", who: "signed in", at: "<app>.<net>/about", spec: "the same public page, though signed in; reachable from the app's menu" },
    { id: "t-sign-out-of-browser", who: "signed in", at: "the sign-in page", spec: "nothing a visitor has to think about" },
    // HELD BEFORE gofractally/psibase#2532 (flows a1-signup, f1-signup-deep, d4-new-provider) AND NOT DONE SINCE: a new
    // account enters by an invite, whose page and whose vault's window know nothing of where the visitor was going.
    { id: "t-signup-ends-in-app", who: "signed out", at: "a page inside an app (<app>.<net>/<page>), then \"Create an account\"", spec: "the page that was asked for, as the new account, with no further question" },
    { id: "t-new-account-from-app", who: "signed in", at: "an app's menu: Switch account > \"New account\"", spec: "the app, as the new account" },
];

// ------------------------------------------------------------ the visitor

const label = (address) => {
    if (address === "about:blank") return "(empty tab)";
    const u = new URL(address);
    if (u.host === root) return `root${u.pathname}`;
    if (!u.host.endsWith(`.${root}`)) return `provider${u.pathname}`;
    return u.host.split(".")[0] + u.pathname;
};
/** A round's own pages: the sign-in page, the sign-up service's, the invite's, the vault's, an app's entering page. */
const ofTheRound = (address) => {
    if (address === "about:blank") return false;
    const u = new URL(address);
    return u.host === `supervisor.${root}` || u.host === `vault.${root}` || u.host === `x-signup.${root}` || u.host === `invite.${root}` || (u.host.endsWith(`.${root}`) && u.pathname.startsWith("/common/enter"));
};

/** A visitor, with every top-level load noted and the vault's question answered as a person would. */
const visitor = async (name) => {
    const p = await person(name, true);
    p.nav = [];
    p.presses = 0;
    p.grants = [];
    p.cancel = 0;
    p.lastNav = Date.now();
    p.accounts = [];
    p.before = new Set();
    // THE VISITOR'S TAB IS `p.page`, WHICHEVER PAGE THAT IS: the one they began in or, after a sign-up, the vault's
    // window they went on in (`adopt`). A page's top-level loads are noted as the visitor's while it is their tab.
    const main = (page, request) => {
        try {
            return request.isNavigationRequest() && request.frame() === page.mainFrame();
        } catch {
            return false;
        }
    };
    /** Notes the top-level loads of `page`: with the visitor's while it is their tab; `held()`: where they are kept until it is known to be (a window). */
    const track = (page, held = () => undefined) => {
        const moved = (q) => main(page, q) && page === p.page && (p.lastNav = Date.now());
        page.on("request", moved);
        page.on("requestfailed", moved);
        page.on("response", (r) => {
            const q = r.request();
            if (!main(page, q)) return;
            const load = { url: q.url(), method: q.method(), redirect: r.status() >= 300 && r.status() < 400, status: r.status() };
            if (page === p.page) p.lastNav = Date.now();
            const hold = held();
            if (hold) hold.push(load);
            else if (page === p.page) p.nav.push(load);
        });
    };
    track(p.page);
    // A WINDOW A PAGE OF THE VISITOR'S OPENED (the switching page, in a window of its own): its
    // loads are noted apart from the tab's, and what it says is heard as the tab's is. THE VAULT'S WINDOW OF A
    // SIGN-UP is such a window until `adopt` makes it the visitor's own: what it loaded and said is then the tab's.
    p.windows = [];
    p.windowNav = [];
    p.opened = new Map();
    p.context.on("page", (opened) => {
        // (A tab this suite opens itself has no opener, and what it says and loads is not this visitor's.
        // A window's documents are counted as they are committed: its requests are not all reported.)
        const info = { said: [], loads: [], seen: [], by: false, own: false };
        p.opened.set(opened, info);
        opened.on("console", (m) => {
            if (info.own) return;
            const line = `[window console.${m.type()}] ${m.text().slice(0, 300)}`;
            info.said.push(line);
            if (info.by) p.log.push(line);
        });
        const committed = (url) => {
            const load = { url, method: "GET", redirect: false, status: 200, page: opened };
            info.loads.push(load);
            if (info.by && !info.own) p.windowNav.push(load);
        };
        opened.on("framenavigated", (f) => f === opened.mainFrame() && f.url() !== "about:blank" && committed(f.url()));
        // (As answered, for a window the visitor goes on in: with what redirected and what was posted. Kept until then.)
        track(opened, () => (info.own ? undefined : info.seen));
        void opened.opener().then(
            (by) => {
                if (!by) return;
                info.by = true;
                if (info.own) return;
                p.windows.push(opened);
                // (The first document may have been committed before this was listening.)
                if (!info.loads.length && opened.url() !== "about:blank") committed(opened.url());
                else p.windowNav.push(...info.loads);
                p.log.push(...info.said);
            },
            () => undefined,
        );
    });
    // What the node answered each time a session was posted to an app's entering route, by a page or by a form.
    p.entered = [];
    p.context.on("response", (r) => {
        const q = r.request();
        if (q.method() === "POST" && new URL(q.url()).pathname === "/common/enter") p.entered.push({ url: q.url().split("#")[0], status: r.status(), switch: /(^|&)mode=switch(&|$)/.test(q.postData() ?? "") });
    });
    // A passkey prompt the visitor closes: refused a moment after it was put (at once would be a
    // browser that wants a touch first, which the vault's page answers with a button).
    await p.context.exposeFunction("__flowsCancel", () => (p.cancel > 0 ? p.cancel-- > 0 : false));
    await p.context.addInitScript(() => {
        if (!navigator.credentials) return;
        for (const m of ["get", "create"]) {
            const orig = navigator.credentials[m].bind(navigator.credentials);
            navigator.credentials[m] = async (o) => {
                if (o && o.publicKey && o.uiMode !== "immediate" && typeof window.__flowsCancel === "function" && (await window.__flowsCancel())) {
                    console.log(`PASSKEY_PROMPT ${m} cancelled at=${location.host}`);
                    await new Promise((r) => setTimeout(r, 700));
                    throw new DOMException("The visitor closed the prompt.", "NotAllowedError");
                }
                return orig(o);
            };
        }
    });
    // The supervisor's switching page says what it shows, as it shows it: the question, or what it
    // says while it goes on by itself (which is there for a moment only).
    await p.context.addInitScript(() => {
        if (window.top !== window || location.pathname !== "/switch.html" || !location.hostname.startsWith("supervisor.")) return;
        const said = new Set();
        try {
            console.log(`SWITCH_PAGE loaded, ${performance.getEntriesByType("navigation")[0].serverTiming.some((e) => e.name === "psibase-visitor") ? "with" : "without"} the visitor's mark (${performance.getEntriesByType("navigation")[0].type})`);
        } catch {
            // Not said.
        }
        const look = () => {
            const ask = document.getElementById("view-ask");
            const working = document.getElementById("view-working");
            const now = ask && !ask.hidden ? "asked" : working && !working.hidden ? `says ${document.getElementById("working-title")?.textContent ?? ""}` : "";
            if (!now || said.has(now)) return;
            said.add(now);
            console.log(`SWITCH_PAGE ${now}`);
        };
        new MutationObserver(look).observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
    });
    // The vault's own page on the way into an app: where it asks, the visitor lets it (once the
    // control is active); what it showed is noted, and the flow says whether a question was due.
    let seen = "";
    let busy = false;
    p.watch = setInterval(async () => {
        if (busy) return;
        busy = true;
        try {
            const at = new URL(p.page.url());
            if (at.host !== `vault.${root}` || at.pathname !== "/grant.html") return;
            const title = ((await p.page.textContent("#title", { timeout: 500 })) ?? "").trim();
            const key = `${p.page.url()}\n${title}`;
            if (key === seen) return;
            if (/ can now use /.test(title)) {
                seen = key;
                p.grants.push({ kind: "shown", title });
            } else if (/^Let .* use .*\?$/.test(title)) {
                seen = key;
                p.grants.push({ kind: "asked", title });
                // (A quiet visit shows the question for an instant and leaves by itself.)
                await p.page.waitForSelector("#act:not([hidden]):not([disabled])", { timeout: 5000 });
                p.grants[p.grants.length - 1].pressed = p.decline ? "no" : "yes";
                ++p.presses;
                await p.page.click(p.decline ? "#cancel" : "#act");
            }
        } catch {
            // Between pages.
        } finally {
            busy = false;
        }
    }, 120);
    return p;
};

/**
 * THE VAULT'S WINDOW OF A SIGN-UP IS THE VISITOR'S OWN (gofractally/psibase#2532): signin-lib.mjs's steps open it
 * (`openVault`, in `carryOn`), give it the device and make it `p.page` where the visitor goes on in it. Here its loads
 * are moved from the windows' count to the tab's, in order (as answered where that was heard: the first document of a
 * window is not always, and is then taken as committed), the first marked as a window's; and what it said is heard
 * once (the shared steps listen to it too, from the moment it has the device).
 */
const adopt = (p, page = p.page) => {
    const info = p.opened.get(page);
    if (!info || info.own) return;
    info.own = true;
    for (let i = p.windowNav.length - 1; i >= 0; --i) if (p.windowNav[i].page === page) p.windowNav.splice(i, 1);
    if (p.windows.includes(page)) p.windows.splice(p.windows.indexOf(page), 1);
    const loads = info.seen.splice(0);
    const first = info.loads[0];
    if (first && loads.find((n) => !n.redirect)?.url.split("#")[0] !== first.url.split("#")[0]) loads.unshift({ ...first });
    if (loads.length) loads[0].opened = true;
    p.nav.push(...loads);
    // What the window said while only this file listened stays; of what both heard, one line of the two.
    const twins = new Map();
    for (const line of p.log) if (line.startsWith("[console.")) twins.set(line, (twins.get(line) ?? 0) + 1);
    for (let i = p.log.length - 1; i >= 0; --i) {
        const line = p.log[i];
        if (!line.startsWith("[window console.") || !info.said.includes(line)) continue;
        const twin = line.replace("[window console.", "[console.");
        if (!twins.get(twin)) continue;
        twins.set(twin, twins.get(twin) - 1);
        p.log.splice(i, 1);
    }
};

const begin = async (p) => {
    // What the tab's history holds before this round: where the visitor has been, and may go back to.
    const history = await p.cdp.send("Page.getNavigationHistory").catch(() => ({ entries: [] }));
    // (Not the round's own page the visitor may be resting on as it begins: the round takes its place.)
    p.before = new Set([p.page.url(), ...history.entries.map((e) => e.url)].filter((u) => !(u === p.page.url() && ofTheRound(u))));
    p.nav.length = 0;
    p.log.length = 0;
    p.grants.length = 0;
    p.entered.length = 0;
    p.windowNav.length = 0;
    p.presses = 0;
};
const press = async (p, target, options = {}) => {
    const at = typeof target === "string" ? p.page.locator(target).first() : target;
    await at.click({ timeout: T, ...options });
    ++p.presses;
};
const passkeyAsked = (p) => p.log.filter((l) => l.includes("PASSKEY_PROMPT")).length;
/** Waits until no top-level load has begun or ended for a while. */
const settle = async (p, quiet = 1500, most = 30000) => {
    const end = Date.now() + most;
    let was = p.page.url();
    for (;;) {
        await p.page.waitForTimeout(250);
        const now = p.page.url();
        if (now !== was) {
            was = now;
            p.lastNav = Date.now();
        }
        if (Date.now() - p.lastNav >= quiet) return;
        if (Date.now() > end) throw new Error(`the tab never came to rest: at ${label(now)}`);
    }
};
const routeOf = (nav) =>
    nav
        .map((n) => {
            const u = new URL(n.url);
            const marks = [n.opened ? "window" : "", n.method === "POST" ? "POST" : "", u.host === `supervisor.${root}` && u.searchParams.has("last") ? "last" : ""].filter(Boolean);
            const said = label(n.url) + (marks.length ? `[${marks.join(",")}]` : "");
            return n.redirect ? `(${said} redirects)` : said;
        })
        .join(" > ");

/**
 * An address typed into a tab (the visitor's, unless another is given). A load that another navigation takes over is
 * not an error: an app's own document, which hands the tab to Home as it starts, is one.
 */
const typed = (p, address, page = p.page) =>
    page.goto(address).catch((e) => {
        if (/interrupted by another navigation|net::ERR_ABORTED|NS_BINDING_ABORTED|superseded|frame was detached/i.test(String(e?.message))) return null;
        throw e;
    });
/** `app`'s page in a tab (the visitor's, unless another is given), wherever it is: Home/ui/e2e/in-home.mjs. */
const pageOf = (p, app, page = p.page) => appIn(page, app, root, { home: homeApp });
/** Whether Home, in the tab, shows `app`'s page, drawn: the tab at `/@<app>/...`, and the app's own document in Home's frame with something in it. */
const shownInHome = async (p, app, page = p.page) => {
    const at = new URL(page.url());
    if (at.host !== `${homeApp}.${root}` || !(at.pathname === `/@${app}` || at.pathname.startsWith(`/@${app}/`))) return false;
    const view = pageOf(p, app, page).frame();
    return !!view && (await view.evaluate(() => document.readyState === "complete" && (document.body?.innerText ?? "").trim().length > 0).catch(() => false));
};
/**
 * Waits until the visitor is on a page of `host` that is the app's own (the entering page is on the app's host too).
 * FOR AN APP THAT IS USED IN HOME that is Home showing the app's page: the app's own address is only passed.
 */
const arrived = async (p, host, ms = 90000) => {
    const end = Date.now() + ms;
    const there = async () => {
        if (IN_HOME.has(host)) return shownInHome(p, host);
        const at = new URL(p.page.url());
        return at.host === `${host}.${root}` && !at.pathname.startsWith("/common/enter") && (await p.page.locator('script[src="/common/enter.js"]').count()) === 0;
    };
    for (;;) {
        try {
            if (await there()) {
                await p.page.waitForTimeout(400);
                if (await there()) return;
            }
        } catch {
            // Between pages.
        }
        if (Date.now() > end) throw new Error(`did not arrive at ${host}: at ${label(p.page.url())}, which shows "${await textOf(p, 160)}"`);
        await p.page.waitForTimeout(150);
    }
};
const textOf = async (p, most = 200) => (await p.page.locator("body").innerText({ timeout: 2000 }).catch(() => "")).replace(/\s+/g, " ").trim().slice(0, most);
const visible = (p, selector) => p.page.locator(selector).first().isVisible().catch(() => false);
/** Whom the node takes this browser for on `host`. */
const sessionAt = async (p, host) => {
    const r = await p.context.request.get(`${S}://${host}.${root}/common/whoami`, { maxRedirects: 0, timeout: 10000 }).catch(() => undefined);
    if (r && r.ok()) {
        const said = await r.json().catch(() => undefined);
        if (said && "account" in said) return said.account ?? undefined;
    }
    return sessionSub(p, host);
};

/**
 * WHAT THE PAGE SHOWS: where the tab rests and, in a word, what a person
 * sees there. `who`: the account the page names, where it names one.
 */
const where = async (p) => {
    const address = p.page.url();
    const at = { address, label: label(address) };
    if (address === "about:blank") return { ...at, kind: "empty", says: "an empty tab" };
    const u = new URL(address);
    if (u.host !== root && !u.host.endsWith(`.${root}`)) return { ...at, kind: "provider", says: "the provider's own page" };
    if (u.host === `supervisor.${root}` && u.pathname === "/switch.html") {
        if (await visible(p, "#view-ask:not([hidden])")) return { ...at, kind: "question", says: `the switching page: "${(await p.page.locator("#ask-title").innerText().catch(() => "")).trim()}"` };
        return { ...at, kind: "working", says: `the switching page: "${(await p.page.locator("#working-title").innerText().catch(() => "")).trim()}"` };
    }
    if (u.host === `supervisor.${root}`) {
        for (const [view, kind] of [["welcome", "first-screen"], ["manage", "manage"], ["refused", "refused"], ["unsupported", "unsupported"], ["working", "working"], ["done", "working"]])
            if (await visible(p, `#view-${view}:not([hidden])`)) return { ...at, kind, says: `the sign-in page: ${kind === "first-screen" ? "its first screen" : kind}`, notice: await p.page.locator("#notice").innerText().catch(() => "") };
        if (await visible(p, "#view-account:not([hidden])")) {
            if (await visible(p, '#acct-list:not([hidden]) button:has-text("Continue as")')) return { ...at, kind: "chooser", says: "the sign-in page: the accounts to choose from" };
            // (An account that signed out is listed to log in to again, with its passkey.)
            if (await visible(p, '#acct-list:not([hidden]) button:has-text("Log in as")')) return { ...at, kind: "log-in-as", says: "the sign-in page: the accounts, to log in to again" };
            if (await visible(p, "#acct-name-form:not([hidden])")) return { ...at, kind: "name", says: "the sign-in page: a name is asked for" };
            return { ...at, kind: "account-step", says: `the sign-in page: "${await p.page.locator("#acct-title").innerText().catch(() => "")}"` };
        }
        return { ...at, kind: "working", says: "the sign-in page, showing nothing to choose" };
    }
    if (u.host === `x-signup.${root}`) {
        // The sign-up service's own pages: the ways it offers, and the one that asks for the invite.
        const notice = await p.page.locator("#notice").innerText().catch(() => "");
        if (u.pathname === "/ready") return { ...at, kind: "signup-ready", says: `the sign-up service's page that makes the invite: "${(await p.page.locator("#lede").innerText().catch(() => "")).trim()}"`, notice };
        return { ...at, kind: "signup-how", says: "the sign-up service's first page", notice };
    }
    if (u.host === `invite.${root}` && u.pathname.startsWith("/i/")) {
        // The invite's own page: the name is asked for; or the account is made; or the invite can not be used.
        const title = (await p.page.locator("main h1").first().innerText().catch(() => "")).replace(/\s+/g, " ").trim();
        if (await visible(p, `${NAME_FORM} #handle`)) return { ...at, kind: "invite-name", says: "the invite's page: a name is asked for", notice: (await p.page.locator(`${NAME_FORM} [role="alert"]:not([hidden])`).innerText({ timeout: 1000 }).catch(() => "")).trim() };
        if (/^Welcome, @/.test(title)) return { ...at, kind: "invite-made", who: title.slice(10), says: `the invite's page: "${title}"` };
        return { ...at, kind: "invite-over", says: `the invite's page: "${title}": "${await textOf(p, 100)}"` };
    }
    if (u.host === `vault.${root}`) {
        const title = (await p.page.locator("#title").innerText().catch(() => "")).trim();
        return { ...at, kind: /^Let .*\?$/.test(title) ? "question" : "vault", says: `the vault's page: "${title}"` };
    }
    if (u.pathname.startsWith("/common/enter") || (await p.page.locator('script[src="/common/enter.js"]').count().catch(() => 0)) > 0)
        return { ...at, kind: "entering", says: `an entering page: "${await textOf(p, 80)}"` };
    if (u.host === `${home}.${root}`) {
        // THE FRONT PAGE IS THE SAME FOR EVERYONE, and has no session. Its bar has the mark of the account in front on
        // this device (named for someone who cannot see it), or a visitor's "Log in" and "Sign up".
        const named = (await p.page.locator("#landing nav .nav-avatar >> visible=true").first().getAttribute("aria-label", { timeout: 1000 }).catch(() => "")) ?? "";
        const who = /^Signed in as ([a-z0-9][a-z0-9-]*)$/.exec(named)?.[1] ?? "";
        if (await visible(p, "#landing")) return { ...at, kind: "public", who, says: who ? `the front page, with ${who}'s mark` : "the front page, as a visitor has it" };
        return { ...at, kind: "failure", says: `the front page's address, showing "${await textOf(p, 80)}"` };
    }
    if (u.host === `${homeApp}.${root}`) {
        // Home names the account on the button of its account panel ("Your account: <name>, fuel ..."); signed out it has none.
        const named = (await p.page.locator("#me").first().getAttribute("aria-label", { timeout: 2000 }).catch(() => "")) ?? "";
        const who = /^Your account: ([a-z][a-z0-9-]*)/.exec(named)?.[1] ?? "";
        // THE APP HOME SHOWS (`/@<app>/<path>`: `app`, and `path`, the app's own), and for the wallet WHOM ITS PAGE
        // NAMES THERE (`within`): the account's line at the top of its side list (Tokens/ui `Summary`: the name, and
        // under it what waits for the account). "" while it names nobody.
        const shown = /^\/@([^/]+)(\/.*)?$/.exec(u.pathname);
        const app = shown?.[1] ?? "";
        let within;
        if (app === wallet) {
            const lines = (await pageOf(p, wallet).locator('[data-testid="your-tokens"]').first().innerText({ timeout: 1500 }).catch(() => "")).split("\n").map((l) => l.trim()).filter(Boolean);
            const under = lines.findIndex((l) => /waiting for you/.test(l));
            within = under > 0 ? lines[under - 1] : "";
        }
        return { ...at, kind: "app", who, app, path: shown ? (shown[2] ?? "/") : undefined, within, says: `Home${u.pathname === "/" ? "" : u.pathname}, as ${who || "nobody it names"}${within === undefined || within === who ? "" : ` (the wallet's page there names ${within || "nobody"})`}` };
    }
    const text = await textOf(p, 4000);
    if (/^\s*(404|Not Found|Error)/i.test(text) || text.length === 0) return { ...at, kind: "failure", says: `a page that shows "${text.slice(0, 80)}"` };
    // An app's page names the account in its account menu ("@name"; "Guest" for nobody).
    let who = "";
    if (await visible(p, '[aria-label="Account menu"]')) {
        if (!(await visible(p, '[role="menu"]'))) await p.page.click('[aria-label="Account menu"]', { timeout: 3000 }).catch(() => undefined);
        const menu = await p.page.locator('[role="menu"]').first().innerText({ timeout: 3000 }).catch(() => "");
        who = /@([a-z][a-z0-9-]*)/.exec(menu)?.[1] ?? "";
        await p.page.keyboard.press("Escape").catch(() => undefined);
        await p.page.locator('[role="menu"]').first().waitFor({ state: "hidden", timeout: 3000 }).catch(() => undefined);
    }
    return { ...at, kind: "app", who, says: `${u.host.split(".")[0]}${u.pathname}, as ${who || "nobody it names"}` };
};
/** Waits for the page to show `name` (an app's page draws who is signed in a moment after it loads). */
const showsAccount = async (p, name, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const at = await where(p).catch(() => ({ kind: "between", says: "between pages" }));
        // (Home showing the wallet: the bar and the wallet's page both name the account.)
        if ((at.kind === "app" || at.kind === "public") && at.who === name && (at.within === undefined || at.within === name)) return at;
        if (Date.now() > end) return at.within === undefined || at.within === name ? at : { ...at, who: "" };
        await p.page.waitForTimeout(400);
    }
};
/** Waits for the wallet's page in Home to name `name`, whoever Home's bar names. */
const showsWithin = async (p, name, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const at = await where(p).catch(() => ({ kind: "between", says: "between pages" }));
        if ((at.kind === "app" && at.within === name) || Date.now() > end) return at;
        await p.page.waitForTimeout(400);
    }
};
/** Waits until `holds()` answers true, looking often; whether it did within `ms`. */
const until = async (holds, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        if (await Promise.resolve(holds()).catch(() => false)) return true;
        if (Date.now() > end) return false;
        await new Promise((later) => setTimeout(later, 150));
    }
};
const showsKind = async (p, kind, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const at = await where(p).catch(() => ({ kind: "between", says: "between pages" }));
        if (at.kind === kind || Date.now() > end) return at;
        await p.page.waitForTimeout(400);
    }
};

// ------------------------------------------------------- what a person does

const newName = (prefix) => `${prefix}${rand()}1`;
/**
 * "Create an account" was pressed (the sign-in page's button for the provider, or the accounts' "New account"):
 * signin-lib.mjs's steps from there. The sign-up service's first page, its provider, the invite's own page where the
 * name is chosen, the vault's window where the passkey is made, Home. THE VISITOR IS IN THE VAULT'S WINDOW FROM THERE
 * (`p.page`, with the device: `p.cdp`, `p.authenticatorId`), and its loads are the tab's (`adopt`).
 *
 * `host`: where the visitor goes after Home, by typing its address (the shared steps' "to-app": a load of the
 * visitor's, not a press), and at an app that asks which account it is to see, "Continue as" the new one (a press).
 * Home itself by default: where the sign-up ends.
 */
const signUpFrom = async (p, name, host = homeApp) => {
    p.handle = name;
    p.accounts.push(name);
    let did;
    try {
        did = await carryOn(p, name, { host: `${host}.${root}` });
    } finally {
        adopt(p);
    }
    // (What the sign-up service's page and the invite's showed on the way: `p.how`, `p.nameForm`.)
    p.presses += did.filter((what) => what !== "to-app").length;
    await arrived(p, host);
};
/**
 * "Create an account" was pressed: the sign-up service's first page, its provider as `handle`, and what comes of that:
 * the invite's page with its name field ready, unless `to` says another. (As signin-lib.mjs `toNameScreen` from its
 * first page on, with the presses counted.)
 */
const byProviderAs = async (p, handle, to = `${NAME_FORM} #handle:not([disabled])`) => {
    await p.page.waitForSelector(HOW, { timeout: T });
    await press(p, HOW);
    // (A provider with a page of its own asks who; the development one answers at once.)
    await p.page.waitForSelector(`#login, ${to}`, { timeout: T });
    if (await visible(p, "#login")) {
        await p.page.fill("#login", handle);
        await press(p, "#approve");
    }
    await p.page.waitForSelector(to, { timeout: T });
};
/** On the invite's page: the name typed, and what the page says of it once it has asked (`#handle-says`). */
const typeName = async (p, name) => {
    await p.page.fill(`${NAME_FORM} #handle`, name);
    await p.page.waitForFunction((typed) => { const says = document.getElementById("handle-says"); return /\bsays (ok|bad)\b/.test(says?.className ?? "") && document.getElementById("handle")?.value === typed; }, name, { timeout: T });
    // (The answer shown is the one for what is typed now: the page asks a moment after the last key.)
    await p.page.waitForTimeout(600);
    return (await p.page.locator("#handle-says").innerText()).trim();
};
/**
 * On the invite's page, a free name typed: "Create passkey" (a press), which opens the vault's window (signin-lib.mjs
 * `openVault`). The window is the visitor's from here (`adopt`); `stay`: they are still on the invite's page (a window
 * that is to close by itself), and `release()` gives them back the device they had.
 */
const createPasskey = async (p, { stay = false } = {}) => {
    const invitePage = p.page;
    ++p.presses;
    const opened = await openVault(p, invitePage);
    adopt(p, opened.vault);
    if (!stay) {
        p.page = opened.vault;
        p.invitePage = invitePage;
    }
    return opened;
};
/** What the network-wide visitor cookie says of who this browser is: the token's own words (its payload), or nothing where there is none. */
const visitorCookie = async (p) => {
    const cookie = (await p.context.cookies()).find((c) => c.name === "__Secure-VISITOR");
    try {
        return cookie ? JSON.parse(Buffer.from(cookie.value.split(".")[1], "base64url").toString()) : undefined;
    } catch {
        return { unreadable: true };
    }
};
/** The visitor cookie names no account: it is the passkey's guest (#2390). */
const visitorIsNoAccount = async (r, p, accounts) => {
    const says = await visitorCookie(p);
    expect(r, !!says && !says.unreadable && !accounts.includes(says.sub), `the network-wide visitor cookie says ${JSON.stringify(says)}, and this browser's accounts are ${accounts.join(", ")}`);
};
/**
 * The vault's window goes on by itself, the device answering the passkey's prompt: the account, and Home. (Where the
 * window asks for a press before the prompt, as for a browser that wants one, it is given: as signin-lib.mjs's steps
 * give it, and as there not counted.)
 */
const toHome = async (p) => {
    const end = Date.now() + 90000;
    for (;;) {
        const at = new URL(p.page.url());
        if (at.host === `${homeApp}.${root}` && !at.pathname.startsWith("/common/enter")) break;
        if (at.host === `vault.${root}`) {
            const title = (await p.page.locator("#title").innerText({ timeout: 1000 }).catch(() => "")).trim();
            if (/not created|close this window|Nothing to do|already have/.test(title)) throw new Error(`the vault's window says "${title}": "${(await p.page.locator("#lede").innerText().catch(() => "")).trim()}"`);
            if (await visible(p, "#act:not([hidden])")) await p.page.click("#act").catch(() => undefined);
        }
        if (Date.now() > end) throw new Error(`the vault's window did not go on to Home: at ${label(p.page.url())}, which shows "${await textOf(p, 160)}"`);
        await p.page.waitForTimeout(300);
    }
    await arrived(p, homeApp);
};
/**
 * Signs up on the way to the wallet. The sign-up ends in Home; then the wallet's own address, typed, which enters the
 * wallet's host as whoever is signed in and ends in Home showing the wallet.
 */
const signUpAtWallet = async (p, name, path = "/") => {
    await typed(p, `${WALLET}${path}`);
    await welcome(p.page);
    await press(p, PROVIDER);
    await signUpFrom(p, name);
    await typed(p, `${WALLET}${path}`);
    await arrived(p, wallet);
};
/**
 * An app is entered as another of this browser's accounts, by the visitor's own choice on the sign-in page's account
 * step. (An account made from an app's accounts is signed in at Home, and the app is still entered as the one before.)
 */
const enterAs = async (p, host, name) => {
    await p.page.goto(`${SIGN_IN}?${new URLSearchParams({ step: "account", app: host, path: "/" })}`);
    await p.page.waitForSelector(`#view-account:not([hidden]) #acct-list button:has-text("Continue as ${name}")`, { timeout: T });
    await p.page.click(`#acct-list button:has-text("Continue as ${name}")`);
    await arrived(p, host);
};
const landing = async (p, from = HOME) => {
    await p.page.goto(`${from}/`);
    await p.page.waitForSelector("#landing a[data-sign-in]", { state: "visible", timeout: T });
};
/**
 * A control the visitor is to press is IN VIEW: shown, and whole within the window as it stands (nothing is scrolled
 * to for them). Said, with where it is, if it is not.
 */
const inView = async (p, at, what) => {
    await at.waitFor({ state: "visible", timeout: T });
    const box = await at.boundingBox();
    const size = p.page.viewportSize();
    if (!box || !size) return;
    if (box.width <= 0 || box.height <= 0 || box.x < 0 || box.y < 0 || box.x + box.width > size.width || box.y + box.height > size.height) throw new Error(`${what} is not in view: it is at ${Math.round(box.x)},${Math.round(box.y)} (${Math.round(box.width)} x ${Math.round(box.height)}) of a window of ${size.width} x ${size.height}`);
};
/**
 * THE ACCOUNT MENU IS HOME'S ACCOUNT PANEL, opened by the account's button in Home's bar: an app's page in Home's
 * frame has no menu of its own (gofractally/psibase#2892), and Home's account is the account of every app in it.
 */
const openMenu = async (p) => {
    const button = p.page.locator("#me");
    await inView(p, button, "the account's button in Home's bar");
    await button.click({ timeout: T });
    await p.page.locator("#panel-me .item").first().waitFor({ state: "visible", timeout: T });
};
/** An item of Home's account panel, by its words; in view before it is pressed (`pressItem`). */
const menuItem = (p, text) => p.page.locator(`#panel-me button.item:has-text("${text}")`).first();
const pressItem = async (p, at, what) => {
    await inView(p, at, what);
    await at.click({ timeout: 8000 });
};
/** Home's account panel, "Log in to another account": to the accounts on the sign-in page, which are Home's (and so every app's in it). */
const toChooser = async (p) => {
    await openMenu(p);
    await pressItem(p, menuItem(p, "Log in to another account"), "\"Log in to another account\" in Home's account panel");
    await p.page.waitForSelector('#view-account:not([hidden]) #acct-list button:has-text("Continue as")', { timeout: T });
};
/** Home's account panel, and the account the panel itself lists under "Switch account". */
const switchByMenu = async (p, name) => {
    // (Tried again if the panel closes under the press; what the panel offers is said if the account is not in it.)
    for (let attempt = 1; ; ++attempt) {
        try {
            await openMenu(p);
            const listed = p.page.locator(`#panel-me button[data-switch="${name}"]`).first();
            if (!(await listed.isVisible({ timeout: 3000 }).catch(() => false))) {
                const offered = await p.page.locator("#panel-me button[data-switch]").evaluateAll((all) => all.map((b) => b.getAttribute("data-switch"))).catch(() => []);
                throw Object.assign(new Error(`Home's account panel does not list ${name} to switch to: it lists ${offered.join(" | ") || "no other account"}`), { final: offered.length > 0 });
            }
            await pressItem(p, listed, `${name} in Home's account panel`);
            return;
        } catch (e) {
            if (e.final || attempt === 3) throw e;
            await p.page.keyboard.press("Escape").catch(() => undefined);
            await p.page.waitForTimeout(500);
        }
    }
};
/**
 * Home's account panel, the account it lists: the switching page opens IN A WINDOW OF ITS OWN, which
 * is returned. `p.pressedAt`: when the visitor pressed.
 */
const switchInWindow = async (p, name) => {
    const opening = p.context.waitForEvent("page", { timeout: T });
    opening.catch(() => undefined);
    await switchByMenu(p, name);
    p.pressedAt = Date.now();
    const opened = await opening.catch(() => undefined);
    if (!opened) throw new Error(`no window was opened for the switch: the tab is at ${label(p.page.url())}`);
    return opened;
};
/** A mark on the tab's document, and when the document began: a page that loads again has neither. */
const markDocument = (p) => p.page.evaluate(() => [(window.__flowsStayed = `${Math.random()}`), performance.timeOrigin].join(" "));
const documentMark = (p) => p.page.evaluate(() => [window.__flowsStayed, performance.timeOrigin].join(" ")).catch(() => "(no document)");
/** Waits until a window has closed; whether it has. */
const closed = async (opened, ms = 60000) => {
    const end = Date.now() + ms;
    while (!opened.isClosed() && Date.now() < end) await new Promise((later) => setTimeout(later, 100));
    return opened.isClosed();
};
/** Waits until the tab's page shows `name`, looking often; how long after the visitor pressed (`p.pressedAt`) it did. */
const shownAfter = async (p, name, ms = 60000) => {
    const end = Date.now() + ms;
    for (;;) {
        const at = await where(p).catch(() => ({ kind: "between" }));
        if (at.kind === "app" && at.who === name && (at.within === undefined || at.within === name)) return Date.now() - p.pressedAt;
        if (Date.now() > end) return undefined;
        await p.page.waitForTimeout(100);
    }
};
/** The supervisor's switching page, asking: what it says, once it does. `page`: the window it is in, where it is not the tab. */
const switchQuestion = async (p, ms = T, page = p.page) => {
    await page.waitForSelector("#view-ask:not([hidden])", { timeout: ms });
    const text = (id) => page.locator(id).innerText().then((t) => t.trim());
    return {
        title: await text("#ask-title"),
        now: await text("#ask-now"),
        to: await text("#ask-to"),
        box: await text("#ask-fast-label"),
        ticked: await page.isChecked("#ask-fast"),
        stay: await text("#ask-stay"),
        go: await text("#ask-switch"),
        // (Not active for a moment after it is shown.)
        active: !(await page.isDisabled("#ask-switch")),
    };
};
/** Presses "Switch to", once it is active; `tick`: the box is set so first. */
const pressSwitch = async (p, tick, page = p.page) => {
    if (tick !== undefined) await page.setChecked("#ask-fast", tick);
    await page.waitForSelector("#ask-switch:not([disabled])", { timeout: 5000 });
    await press(p, page.locator("#ask-switch"));
};
/**
 * The tab goes to the sign-in page's address for a switch (`account.links.switchTo(name)`), which
 * sends it on to the switching page; where that asks, the visitor presses "Switch to". On to the wallet.
 */
const switchByAddress = async (p, address) => {
    await p.page.goto(address);
    await Promise.race([p.page.waitForSelector("#view-ask:not([hidden])", { timeout: T }), arrived(p, wallet, T)]).catch(() => undefined);
    if (await visible(p, "#view-ask:not([hidden])")) await pressSwitch(p);
    await arrived(p, wallet);
};
/** What the switching page showed on the way, as it noted it itself (`visitor`): "asked", or what it said while going on. */
const switchSaid = (p) => p.log.filter((l) => l.includes("SWITCH_PAGE ")).map((l) => l.slice(l.indexOf("SWITCH_PAGE ") + 12));
/** Whether the wallet switches without asking, by the supervisor's own record (read on a page of the supervisor's). */
const fastFor = async (p, host) => {
    const tab = await p.context.newPage();
    try {
        await tab.goto(`${S}://supervisor.${root}/assets/nothing-here`);
        return await tab.evaluate((app) => JSON.parse(localStorage.getItem("psibase.switch.fast.v1") ?? "{}")[app] === true, host);
    } finally {
        await tab.close();
        await p.page.bringToFront().catch(() => undefined);
    }
};
/**
 * The wallet's balances of whoever its page in Home's frame acts for now, and whose the wallet's client plugin says
 * they are: asked in the wallet's own document, where it is (the frame), of the plugin that document has.
 */
const walletBalances = async (p, page = p.page) => {
    const view = pageOf(p, wallet, page).frame();
    if (!view) throw new Error(`the wallet's page is not in Home's frame: the tab is at ${label(page.url())}`);
    return view.evaluate(async () => {
        const lib = await import("/common/common-lib.js");
        const list = await lib.clientPlugin().call("balances", { page: { first: 50, after: null, last: null, before: null } });
        return { user: (await lib.clientPlugin().call("summary")).user, lines: JSON.stringify(list.edges.map((e) => [e.node.token.id, e.node.amount]).sort()) };
    });
};
const continueAs = (p, name) => press(p, `#acct-list button:has-text("Continue as ${name}")`);
/** Home's account panel: Sign out. (Out of every app, for this account on this browser: its way back is "Log in as", with the passkey.) */
const signOutByMenu = async (p) => {
    await openMenu(p);
    await pressItem(p, menuItem(p, "Sign out"), "\"Sign out\" in Home's account panel");
};
/** Home's own first page for nobody: "Sign in to open your apps." */
const HOME_WELCOME = "#welcome:not([hidden])";
/**
 * Home's own sign-in, for a visitor whose account is on this browser while Home is nobody's: the button in Home's bar
 * ("Sign up / Sign in") and, where the accounts are shown, "Continue as" the account.
 */
const signInHome = async (p, name) => {
    await p.page.goto(`${S}://${homeApp}.${root}/`);
    const button = p.page.locator("#me");
    await inView(p, button, "the button in Home's bar");
    await button.click({ timeout: T });
    const choice = `#view-account:not([hidden]) #acct-list button:has-text("Continue as ${name}")`;
    const there = await until(async () => (await visible(p, choice)) || ((await where(p)).kind === "app" && (await where(p)).who === name), 60000);
    if (!there) throw new Error(`Home's own sign-in led to ${label(p.page.url())}, which shows "${await textOf(p, 120)}"`);
    if (await visible(p, choice)) await p.page.click(choice);
    await arrived(p, homeApp);
    const at = await showsAccount(p, name);
    if (at.who !== name) throw new Error(`after Home's own sign-in, Home shows ${at.says} and not ${name}`);
};
const typeAndLogIn = async (p, name) => {
    await welcome(p.page);
    await p.page.fill("#start-name", name);
    await p.page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
    await press(p, "#btn-create");
};
/** Signs out of this browser on the sign-in page's own step, as "Sign out" there does. */
const signOutOfBrowser = async (p) => {
    await p.page.goto(`${SIGN_IN}?step=manage&app=${wallet}&path=/`);
    await p.page.waitForSelector("#btn-forget:not([hidden])", { timeout: T });
    await p.page.click("#btn-forget");
    await welcome(p.page);
    await p.page.goto("about:blank");
};
/** The app's session is gone, as when it ran out; and the sign-in page's eight seconds of "sent straight back" pass. */
const sessionGone = async (p, host) => {
    await p.context.clearCookies({ name: "__Host-SESSION", domain: `${host}.${root.replace(/:\d+$/, "")}` });
    await p.page.goto("about:blank");
    await p.page.waitForTimeout(8500);
};

/** Deletes what the vault's frame keeps of grants under `origin`'s pages, as when the browser clears that storage. */
const dropGrantsUnder = async (p, origin) => {
    const tab = await p.context.newPage();
    try {
        await tab.goto(`${S}://vault.${root}/assets/nothing-here`);
        await tab.evaluate(async (name) => {
            if (!(await indexedDB.databases()).some((d) => d.name === name)) return;
            const db = await new Promise((ok, no) => {
                const q = indexedDB.open(name);
                q.onsuccess = () => ok(q.result);
                q.onerror = () => no(q.error);
            });
            const run = (mode, fn) =>
                new Promise((ok, no) => {
                    const q = fn(db.transaction("vaults", mode).objectStore("vaults"));
                    q.onsuccess = () => ok(q.result);
                    q.onerror = () => no(q.error);
                });
            for (const id of (await run("readonly", (st) => st.getAllKeys())).map(String).filter((id) => id.startsWith("grant:"))) await run("readwrite", (st) => st.delete(id));
            db.close();
        }, `psibase-vault@${origin}`);
    } finally {
        await tab.close();
    }
};

// -------------------------------------------------------------- the visitors
//
// Flows that follow from one another share a visitor. One that finds its
// visitor missing or left somewhere unknown by a flow that failed makes a
// new one and brings it to the state it needs, unmeasured.

const V = {};
let made = 0;
const fresh = async (key) => (V[key] = await visitor(`${key}-${++made}`));
/** A visitor signed up on the way to the wallet (or already there), resting on the wallet as their account. */
const walletMember = async (key) => {
    let p = V[key];
    if (!p || p.broken || !p.name) {
        p = await fresh(key);
        p.name = newName("fm");
        await signUpAtWallet(p, p.name);
    }
    await typed(p, `${WALLET}/`);
    await arrived(p, wallet);
    const at = await showsAccount(p, p.name);
    if (at.who !== p.name) throw new Error(`to begin with, the wallet shows ${at.says} and not ${p.name}`);
    return p;
};
/** A visitor signed up from the front page's button, resting on the front page, which has their mark. */
const homeMember = async (key) => {
    let p = V[key];
    if (!p || p.broken || !p.name) {
        p = await fresh(key);
        p.name = newName("fh");
        await landing(p);
        await p.page.click("#landing a[data-sign-in] >> visible=true");
        await welcome(p.page);
        await press(p, PROVIDER);
        // (The sign-up ends in Home; the front page, opened after it, has the account's mark.)
        await signUpFrom(p, p.name);
    }
    await p.page.goto(`${HOME}/`);
    const at = await showsAccount(p, p.name);
    if (at.who !== p.name) throw new Error(`to begin with, the front page shows ${at.says} and not ${p.name}'s mark`);
    return p;
};
/**
 * A second account made from Home's account panel through the provider ("Log in to another account", then the
 * accounts' "New account"). It is signed in at Home, where its sign-up ends, so Home and the wallet's page in it are
 * the new account's. THE WALLET'S OWN HOST IS STILL ENTERED AS THE FIRST: the new one is then chosen for it too
 * (`enterAs`), so that the wallet's host has been entered as both, as Home has.
 */
const secondThroughProvider = async (p, name) => {
    await toChooser(p);
    await press(p, '#acct-list button[data-signup="provider"]');
    await signUpFrom(p, name);
    await enterAs(p, wallet, name);
};
/** A visitor with two accounts on the browser, resting in Home on the wallet, as whoever Home is entered as (the second, to begin with). */
const pairMember = async (key) => {
    let p = V[key];
    if (!p || p.broken || !p.name || !p.second) {
        p = await walletMember(key);
        p.second = newName("fs");
        await secondThroughProvider(p, p.second);
    }
    await typed(p, `${WALLET}/`);
    await arrived(p, wallet);
    return p;
};
/**
 * A visitor who pressed "Sign out" in Home's account panel, resting on Home's own first page for nobody. THE ACCOUNT
 * IS OUT OF EVERY APP: Home's session and the wallet's host's are gone, and its way back is the accounts' "Log in as",
 * with the passkey.
 */
const signedOutByHome = async (key) => {
    const p = V[key];
    if (p && !p.broken && p.signedOut) {
        await p.page.goto(`${S}://${homeApp}.${root}/`);
    } else {
        const q = await walletMember(key);
        await signOutByMenu(q);
        q.signedOut = true;
    }
    await V[key].page.waitForSelector(HOME_WELCOME, { timeout: T });
    return V[key];
};
/**
 * A visitor LOGGED OUT OF THE WALLET'S OWN HOST and of nothing else, resting on the accounts: by the sign-in page's own
 * question, "Log out of <the wallet>?", and the press on it. (No menu leads there now: the address is one the account
 * library writes for an app's own "Log out", and anyone can write it; what it does by itself is
 * e4-not-logged-out-by-an-address's.)
 */
const loggedOutOfWallet = async (key) => {
    const chooser = '#view-account:not([hidden]) #acct-list button:has-text("Continue as")';
    const p = V[key];
    if (p && !p.broken && p.loggedOut) {
        await typed(p, `${WALLET}/`);
    } else {
        const q = await walletMember(key);
        await q.page.goto(`${SIGN_IN}?${new URLSearchParams({ app: wallet, path: "/", intent: "guest" })}`);
        await q.page.waitForSelector("#view-leave:not([hidden])", { timeout: T });
        await q.page.click("#leave-go");
        q.loggedOut = true;
    }
    await V[key].page.waitForSelector(chooser, { timeout: T });
    return V[key];
};
/** A visitor who had an account here and signed out of this browser. */
const signedOutMember = async (key) => {
    let p = V[key];
    if (!p || p.broken || !p.name) {
        p = await fresh(key);
        p.name = newName("fo");
        await signUpAtWallet(p, p.name);
    }
    await signOutOfBrowser(p);
    return p;
};

// ------------------------------------------------------------- the measures

const rows = [];
/** What a flow notes and does not hold: behaviour that is wanted and is not what happens today, or a part of it that could not be walked. */
const notes = [];
const note = (r, what) => {
    r.note = r.note ? `${r.note}; ${what}` : what;
    notes.push(`${r.id}: ${what}`);
    console.log(`     NOTE ${r.id}: ${what}`);
};
const expect = (r, ok, what) => {
    if (!ok) r.fails.push(what);
    return ok;
};

/**
 * THE END: the session of `host`, what the page shows, and both again after a reload.
 * `end`: { host, as } an app's page as an account (FOR AN APP THAT IS USED IN HOME: Home showing that app's page, with
 * the session of the app's own host the account's; `app`: Home showing `app`'s page, where `host` is Home, whose
 * session is then the one meant; `path`: the app's own path); { host, public } the public page, whose host has
 * nobody's session (`front`: whose mark its bar has; null: a visitor's bar); { signIn: kind, host } a screen of the
 * sign-in page, with nobody signed in to `host`; { welcome, hosts } Home's own first page for nobody, with nobody
 * signed in to any of `hosts`.
 */
const endState = async (r, p, end) => {
    const once = async (when) => {
        let ok = true;
        if (end.signIn) {
            const at = await showsKind(p, end.signIn);
            ok = expect(r, at.kind === end.signIn, `${when}: the tab rests on ${at.says}, not on the sign-in page's ${end.signIn}`) && ok;
            if (end.says && when === "the end") ok = expect(r, end.says.test(at.notice ?? ""), `${when}: the first screen says "${at.notice ?? ""}"`) && ok;
            const who = await sessionAt(p, end.host);
            ok = expect(r, !who, `${when}: ${end.host}'s session is ${who}, and nobody chose an account`) && ok;
            return { ok, says: at.says };
        }
        if (end.welcome) {
            const shown = await p.page.locator(HOME_WELCOME).first().waitFor({ state: "visible", timeout: T }).then(() => true, () => false);
            const at = await where(p);
            ok = expect(r, shown && at.kind === "app" && !at.who && !at.app, `${when}: the tab rests on ${at.says}${shown ? "" : `, which shows "${await textOf(p, 100)}"`}, not on Home's own first page for nobody`) && ok;
            for (const host of end.hosts) {
                const who = await sessionAt(p, host);
                ok = expect(r, !who, `${when}: ${host}'s session is ${who}, after "Sign out"`) && ok;
            }
            return { ok, says: shown ? `Home's first page for nobody: "${await textOf(p, 60)}"` : at.says };
        }
        if (end.public) {
            const at = await showsKind(p, "public");
            ok = expect(r, at.kind === "public", `${when}: the tab rests on ${at.says}, not on the public page`) && ok;
            const who = await sessionAt(p, end.host);
            ok = expect(r, !who, `${when}: ${end.host}'s session is ${who} and the page is the public one`) && ok;
            if ("front" in end) ok = expect(r, (at.who ?? "") === (end.front ?? ""), `${when}: the tab rests on ${at.says}, and ${end.front ? `${end.front}'s mark` : "a visitor's bar"} was expected`) && ok;
            return { ok, says: at.says };
        }
        const who = await sessionAt(p, end.host);
        ok = expect(r, who === end.as, `${when}: ${end.host}'s session is ${who ?? "nobody's"}, not ${end.as}'s`) && ok;
        // (`barMayDiffer`: only whom the wallet's page in Home names is held; who Home's bar names is the flow's to say.)
        const at = end.barMayDiffer ? await showsWithin(p, end.as) : await showsAccount(p, end.as);
        ok = expect(r, at.kind === "app" && (end.barMayDiffer ? at.within === end.as : at.who === end.as), `${when}: the session is ${who ?? "nobody's"} and the page shows ${at.says}`) && ok;
        // (An app that is used in Home is shown THERE: the tab rests in Home, at the app's place.)
        const inHome = end.app ?? (IN_HOME.has(end.host) ? end.host : undefined);
        if (inHome) ok = expect(r, at.app === inHome && (await shownInHome(p, inHome)), `${when}: the tab rests on ${at.says}, not in Home on ${inHome}'s page`) && ok;
        if (end.path) ok = expect(r, (inHome ? at.path : new URL(p.page.url()).pathname) === end.path, `${when}: the visitor is at ${inHome ? `${at.app}${at.path}` : new URL(p.page.url()).pathname}, not ${end.path}`) && ok;
        return { ok, says: at.says };
    };
    const first = await once("the end");
    const before = passkeyAsked(p);
    await p.page.reload().catch(() => undefined);
    await settle(p);
    const again = await once("after a reload");
    expect(r, passkeyAsked(p) === before, "a reload asked for the passkey");
    r.end = first.ok && again.ok ? "ok" : "WRONG";
    r.endSays = first.says + (again.says === first.says ? "" : ` / reloaded: ${again.says}`);
};

/**
 * BACK, once and twice. Each time: where the tab rests, what it shows, and what was loaded on the
 * way there. `allow`: kinds of the sign-in page that are a place to rest for this flow (the accounts,
 * for a visitor who is logged out of the app the entry was for). `names`: whom an app's page may
 * name. `never`: whom it must not (an account that logged out of it: a page of the app that the
 * browser kept, shown again, is not to be signed back in by the keys that were placed for it).
 * `host`: the app the round ended in, whose pages `names` is about.
 */
const backWalk = async (r, p, { allow = [], names = [], never = [], host } = {}) => {
    const found = [];
    let ok = true;
    for (const n of [1, 2]) {
        const from = p.page.url();
        p.nav.length = 0;
        const asked = passkeyAsked(p);
        const questions = p.grants.length;
        await p.page.goBack({ waitUntil: "commit", timeout: 15000 }).catch(() => undefined);
        await settle(p, 2000).catch(() => undefined);
        // (An app's page names who is signed in a moment after it loads.)
        let at = await where(p);
        if (at.kind === "app" && !at.who && names.length) at = await showsAccount(p, names[0], 8000);
        const through = p.nav.filter((v) => !v.redirect && ofTheRound(v.url));
        let bad = "";
        if (passkeyAsked(p) > asked) bad = "the passkey was asked for";
        else if (p.grants.length > questions) bad = "the vault's page was reached";
        else if (["empty", "provider", "public"].includes(at.kind)) bad = "";
        else if (at.kind === "app" && never.includes(at.who)) bad = `the page names ${at.who}, who logged out of it`;
        // (`names` are whom the round's own app may name. A page of ANOTHER app that the tab was on before the round
        // names whom that app is entered as: Home, in the window a sign-up ended in, names the account made there.)
        // (The pages of an app that is used in Home are Home's own, `/@<app>/...`.)
        else if (at.kind === "app") bad = through.length ? `a round ran again by itself (${routeOf(p.nav)})` : names.length && !names.includes(at.who) && !(host && new URL(at.address).host !== `${IN_HOME.has(host) ? homeApp : host}.${root}` && p.before.has(at.address)) ? `the page names ${at.who || "nobody"}` : "";
        else if (["question", "entering", "failure", "refused", "working"].includes(at.kind)) bad = "that is the middle of a round";
        else if (at.address === from) bad = "Back does not leave this page";
        else if (allow.includes(at.kind) || p.before.has(at.address)) bad = "";
        else bad = "that is the middle of a round";
        found.push(`${n}: ${at.says}${at.address === from ? " (the tab did not move)" : ""}${bad ? ` — NOT ACCEPTABLE: ${bad}` : ""}`);
        if (bad) ok = false;
        expect(r, !bad, `Back, ${n === 1 ? "once" : "twice"}: ${at.says}: ${bad}`);
    }
    r.back = ok ? "ok" : "WRONG";
    r.backSays = found.join("; ");
};

/** One flow: the visitor's own actions (`act`), from the first to resting; then the end, a reload, and Back. */
const measure = async (r, p, { act, end, back }) => {
    r.p = p;
    await begin(p);
    await act();
    await settle(p);
    const def = r.def;
    r.loads = p.nav.filter((n) => !n.redirect).length;
    r.route = routeOf(p.nav);
    const inWindows = p.windowNav;
    r.window = inWindows.filter((n) => !n.redirect).length;
    if (inWindows.length) r.route += `${r.route ? "; " : ""}in a window of its own: ${routeOf(inWindows)}`;
    if (def.window !== undefined) expect(r, r.window <= mode(def.window), `${r.window} loads in windows the page opened, and the design needs ${mode(def.window)}`);
    // FLOWS_ADDRESSES=1: the addresses in full (long values cut short), to see what a load was for.
    if (process.env.FLOWS_ADDRESSES === "1") for (const n of p.nav) console.log(`       ${n.method} ${n.status} ${n.url.replace(/=([^&#]{24})[^&#]*/g, "=$1…")}`);
    r.passkey = passkeyAsked(p);
    r.presses = p.presses;
    const asked = p.grants.filter((g) => g.kind === "asked");
    r.asked = asked.length;
    expect(r, r.loads <= mode(def.max), `${r.loads} loads, and the design needs ${mode(def.max)} (${mode(def.why)})`);
    expect(r, r.passkey === mode(def.passkey), `the passkey was asked for ${r.passkey} time(s), expected ${mode(def.passkey)}`);
    expect(r, r.presses <= mode(def.presses), `${r.presses} presses on the way, expected ${mode(def.presses)}`);
    expect(r, r.asked === mode(def.asked), `the vault's page asked ${r.asked} time(s) (${asked.map((g) => `"${g.title}"`).join(", ") || "nothing"}), expected ${mode(def.asked)}`);
    await endState(r, p, end);
    if (back !== false) await backWalk(r, p, { host: end.host, ...(back ?? {}) });
};

/**
 * WHAT THE CHAIN UNDER TEST LACKS for a flow that `needs` something, in words; nothing where it has it.
 * "provider-page": the sign-up service's first way is a provider with a page of its own (#login, #approve), under
 * which the visitor is who they say (`handle`). The development provider has no page, and every sign-up by it is an
 * identity of its own. "outside": a page that is not on this network answers at OUTSIDE_PAGE. "bitcoin": the Bitcoin
 * app is installed, as the walk is told (BITCOIN_APP).
 */
const has = {};
const lacking = async (need) => {
    if (!(need in has)) {
        const asker = await browser.newContext();
        try {
            if (need === "provider-page") {
                const status = await (await asker.request.get(`${S}://x-signup.${root}/status`, { timeout: 15000 })).json().catch(() => ({}));
                const first = status.providers?.[0]?.name;
                has[need] = first && first !== "dev" ? "" : `the sign-up service's first way is ${first ? `the development provider ("${first}")` : "none"}: the chain has no provider with a page of its own (#login, #approve), under which a visitor is the identity they type`;
            } else if (need === "outside") {
                const answered = await asker.request.get(OUTSIDE, { timeout: 5000 }).then((r) => r.ok(), () => false);
                has[need] = answered ? "" : `nothing answers at ${OUTSIDE} (OUTSIDE_PAGE): the flow starts from a page that is not on this network`;
            } else if (need === "bitcoin") {
                // (A visitor cannot ask whether an app is installed: every host answers one with the way in. So the walk is told.)
                has[need] = process.env.BITCOIN_APP ? "" : "the walk was not told that this chain has the Bitcoin app (BITCOIN_APP=<its account>: `btc`), which is not in the network's default packages";
            } else throw new Error(`no such need: ${need}`);
        } finally {
            await asker.close();
        }
    }
    return has[need];
};

const ONLY = (process.env.FLOWS ?? "").split(",").filter(Boolean);
const flow = async (id, walk) => {
    const def = FLOWS.find((f) => f.id === id);
    if (!def) throw new Error(`no such flow in the table: ${id}`);
    const r = { id, def, fails: [], loads: "", route: "", passkey: "", presses: "", asked: "", end: "", back: "" };
    rows.push(r);
    if (ONLY.length && !ONLY.includes(id)) return void (r.skipped = "not asked for");
    if (def.only && def.only !== MODE) return void (r.skipped = `only as ${def.only}`);
    const lacks = def.needs ? await lacking(def.needs) : "";
    if (lacks) {
        console.log(`skip ${id}: ${lacks}`);
        return void (r.skipped = `skip: ${lacks}`);
    }
    const began = Date.now();
    try {
        await Promise.race([walk(r), new Promise((_, no) => setTimeout(() => no(new Error("the flow took more than five minutes")), 300000))]);
    } catch (e) {
        r.fails.push(`STOPPED: ${String(e.message).split("\n")[0]}`);
        if (r.p) {
            r.p.broken = true;
            r.stoppedAt = `${label(r.p.page.url())}, which shows "${await textOf(r.p, 200)}"`;
            r.shot = `${shots}/flows-${MODE}-${id}.png`;
            await r.p.page.screenshot({ path: r.shot, fullPage: true }).catch(() => undefined);
            r.log = r.p.log.slice(-15);
        }
    }
    const took = `${Math.round((Date.now() - began) / 1000)} s`;
    if (!r.fails.length) console.log(`ok   ${id}: ${r.loads} loads (${mode(def.max)})${def.window !== undefined ? `, ${r.window} in a window (${mode(def.window)})` : ""}${r.took ? `, ${r.took}` : ""}, passkey ${r.passkey}, presses ${r.presses}; ${r.route}  [${took}]`);
    else {
        console.log(`FAIL ${id}: ${r.loads || "?"} loads (${mode(def.max)}); ${r.route}  [${took}]`);
        for (const f of r.fails) console.log(`     - ${f}`);
        if (r.stoppedAt) console.log(`     at ${r.stoppedAt}  (${r.shot})`);
        for (const l of r.log ?? []) console.log(`       ${l}`);
    }
    if (r.backSays) console.log(`     Back ${r.backSays}`);
    // FLOWS_LOG=<text>: the lines of the browser's console that have the text in them, to see what a page said on the way.
    if (process.env.FLOWS_LOG && r.p) for (const l of r.p.log.filter((l) => l.includes(process.env.FLOWS_LOG))) console.log(`       ${l.slice(0, 400)}`);
};

// ------------------------------------------------------------------ the run

console.log(`flows, as ${SAFARI ? "Safari (every framed origin's storage kept apart)" : "any browser (storage shared)"}, on ${root}\n`);

// ---- V1: signs up on the way to the wallet, and uses Home's account panel with the wallet open.

await flow("a1-signup", async (r) => {
    const p = await fresh("one");
    p.name = newName("fa");
    await measure(r, p, {
        act: async () => {
            await typed(p, `${WALLET}/`);
            await welcome(p.page);
            await press(p, PROVIDER);
            await signUpFrom(p, p.name);
        },
        // THE SIGN-UP ENDS IN HOME, in the vault's window, AND HOME SHOWS THE WALLET, where the round began: the
        // sign-up service is told the app and the page (`next=`), and Home opens them. (The wallet's own host is
        // entered by nobody for it: the wallet's page in Home's frame is Home's account's.)
        end: { host: homeApp, as: p.name, app: wallet },
        back: { names: [p.name] },
    });
    const own = await sessionAt(p, wallet);
    expect(r, !own, `the sign-up, which ended in Home, entered the wallet's own host as ${own}`);
});

// What the vault's window shows while the passkey and the account are made, and Home's entering page while the two
// frames collect: each told to the console as it appears, since neither waits for the visitor.
const WATCH_SIGNUP = () => {
    if (window.top !== window) return;
    const told = {};
    const tell = () => {
        const text = (id) => document.getElementById(id)?.textContent ?? "";
        if (location.pathname === "/passkey.html") {
            const title = text("title");
            if (title && title !== told.title) console.log(`SIGNUP_TITLE ${(told.title = title)}`);
            const wait = document.getElementById("wait");
            if (wait && !wait.hidden) {
                // (Short lines: the console's are cut at 300 characters where they are kept.)
                const own = [...document.querySelectorAll("#wait ul.safe li")].map((li) => li.textContent ?? "");
                const now = JSON.stringify({
                    title,
                    saidMarkup: document.getElementById("said")?.children.length ?? -1,
                    own: own.length,
                    keys: /only your public keys/.test(own[0] ?? ""),
                    backup: /backup/.test(own[2] ?? ""),
                });
                if (now !== told.wait) console.log(`SIGNUP_WAIT ${(told.wait = now)}`);
                const said = document.getElementById("said-box")?.hidden ? "" : text("said");
                if (said !== told.said) console.log(`SIGNUP_SAID ${(told.said = said)}`);
            }
        }
        const status = text("status");
        if (location.pathname === "/common/enter" && status && status !== told.status) console.log(`ENTERING_STATUS ${(told.status = status)}`);
    };
    new MutationObserver(tell).observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
};

await flow("a1-signup-at-vault", async (r) => {
    const p = await fresh("atvault");
    p.name = newName("fv");
    await p.page.context().addInitScript(WATCH_SIGNUP);
    // Who sends the transaction that creates the account: the invite's own page, at its own host.
    const sent = [];
    p.context.on("response", (answer) => {
        const q = answer.request();
        if (q.method() === "POST" && new URL(q.url()).pathname.endsWith("/push_transaction")) sent.push(`${new URL(q.url()).host} ${answer.status()}`);
    });
    let pages = [];
    await measure(r, p, {
        act: async () => {
            await typed(p, `${WALLET}/`);
            await welcome(p.page);
            await press(p, PROVIDER);
            await signUpFrom(p, p.name);
            await settle(p);
            pages = p.nav.filter((n) => !n.redirect).map((n) => new URL(n.url));
        },
        end: { host: homeApp, as: p.name },
        back: { names: [p.name] },
    });
    const lines = (mark) => p.log.filter((l) => l.includes(`${mark} `) || l.endsWith(mark)).map((l) => l.slice(l.indexOf(mark) + mark.length + 1));
    // The sign-up service's first page: the ways it offers, and what its invite carries.
    expect(r, (p.how?.ways.length ?? 0) > 0 && /show that you are a person/.test(p.how?.said ?? "") && /invites you/.test(p.how?.said ?? ""), `the sign-up service's first page showed ${JSON.stringify(p.how)}`);
    // The invite's own page: a HOST'S invite welcomes the visitor to the network and names no account (Invite/ui/src/rows.ts,
    // `headOf`), no name proposed (the provider's handle is not one), and what its button makes.
    expect(r, /^Welcome to \S/.test(p.nameForm?.said ?? "") && !(p.nameForm?.said ?? "").includes("@") && p.nameForm?.proposed === "" && p.nameForm?.button === "Create passkey", `the invite's page showed ${JSON.stringify(p.nameForm)}`);
    // The vault's window made the passkey and waited for the account, in its own words; nothing there is another host's.
    const titles = lines("SIGNUP_TITLE");
    expect(r, titles.includes("Creating your passkey"), `the vault's window showed, in turn: ${titles.join(" | ") || "nothing"}`);
    const waits = lines("SIGNUP_WAIT").map((l) => JSON.parse(l));
    expect(r, waits.length > 0, "the vault's window did not show that it was waiting for the account");
    const first = waits[0] ?? {};
    const said = lines("SIGNUP_SAID");
    expect(r, first.title === `Creating ${p.name}`, `the vault's window waited under "${first.title}"`);
    expect(r, first.own === 3 && first.keys && first.backup, `the vault's own words while it waits: ${JSON.stringify(first)}`);
    expect(r, waits.every((w) => w.saidMarkup === 0) && said.every((l) => l.length === 0), `words that are not the vault's own were shown in its window while it waited: ${JSON.stringify(said)}`);
    // The route: the sign-up service's two pages, the invite's, the vault's (for an invite, with no ticket of the
    // sign-up service's), Home's entering page, Home; and no page of the supervisor after the vault's.
    const at = (test) => pages.findIndex(test);
    const order = [
        at((u) => u.host === `x-signup.${root}` && u.pathname === "/"),
        at((u) => u.host === `x-signup.${root}` && u.pathname === "/ready"),
        at((u) => u.host === `invite.${root}` && u.pathname.startsWith("/i/")),
        at((u) => u.host === `vault.${root}` && u.pathname === "/passkey.html" && u.searchParams.get("do") === "invite"),
        at((u) => u.host === `${homeApp}.${root}` && u.pathname === "/common/enter"),
        at((u) => u.host === `${homeApp}.${root}` && !u.pathname.startsWith("/common/enter")),
    ];
    expect(r, order.every((n, i) => n >= 0 && (i === 0 || n > order[i - 1])), `the sign-up did not go by the sign-up service's two pages, the invite's, the vault's window, Home's entering page and Home, in that order (${order.join(",")}): ${r.route}`);
    const vaultAt = order[3];
    expect(r, vaultAt >= 0 && !pages.slice(vaultAt + 1).some((u) => u.host.startsWith("supervisor.")), `a page of the supervisor was visited after the vault's: ${r.route}`);
    expect(r, vaultAt >= 0 && pages[vaultAt].searchParams.get("account") === p.name && pages[vaultAt].searchParams.get("app") === homeApp && !pages[vaultAt].searchParams.has("ticket"), `the vault's window was opened at ${pages[vaultAt]?.href}`);
    // The account was created by the invite's page, with the invite's own key: the sign-up service sent nothing.
    expect(r, sent.some((l) => l === `invite.${root} 200`) && !sent.some((l) => l.startsWith("x-signup.")), `transactions were sent by: ${sent.join(", ") || "nobody"}`);
    // Home's entering page said what it was doing while the two frames collected.
    expect(r, lines("ENTERING_STATUS").some((l) => l.startsWith("Finishing sign-in")), `Home's entering page showed ${JSON.stringify(lines("ENTERING_STATUS"))}`);
    // The invite's page, left behind in the tab, says the account is made and where the visitor went on.
    const behind = p.invitePage && !p.invitePage.isClosed() ? (await p.invitePage.locator("main").innerText().catch(() => "")).replace(/\s+/g, " ").trim() : "(closed)";
    expect(r, behind.includes(`Welcome, @${p.name}`) && /Your account is made\..* open in the other window/.test(behind), `the invite's page, left behind, says "${behind.slice(0, 160)}"`);
    // The identity every host of the network counts this browser under is the passkey's guest, never the new account.
    await visitorIsNoAccount(r, p, [p.name]);
    // Nothing of the round is left in the address the visitor ends on.
    expect(r, !/ticket=|arrived=/.test(p.page.url()), `the visitor rests on ${p.page.url()}`);
});

await flow("a4-open", async (r) => {
    const p = await walletMember("one");
    await p.page.goto("about:blank");
    await measure(r, p, {
        act: async () => {
            await typed(p, `${WALLET}/`);
            await arrived(p, wallet);
        },
        end: { host: wallet, as: p.name },
        back: false,
    });
});

await flow("d4-chooser-back", async (r) => {
    const p = await walletMember("one");
    await measure(r, p, {
        act: async () => {
            await toChooser(p);
            await p.page.goBack({ waitUntil: "commit" });
            await arrived(p, wallet);
        },
        end: { host: homeApp, as: p.name, app: wallet },
        back: false,
    });
});

await flow("d4-continue-same", async (r) => {
    const p = await walletMember("one");
    await measure(r, p, {
        act: async () => {
            await toChooser(p);
            await continueAs(p, p.name);
            await arrived(p, wallet);
        },
        end: { host: homeApp, as: p.name, app: wallet },
        back: { names: [p.name] },
    });
    // (The same account is no switch: the switching page has no part in it.)
    expect(r, !r.route.includes("switch.html"), `the route goes by the switching page: ${r.route}`);
});

/** The accounts' page ("Account & keys") as Home shows it: in Home's own frame, at `/@supervisor/`, as an app's page is. */
const MANAGE_IN_HOME = '#stage > iframe[data-app="supervisor"]';
const toManage = async (p) => {
    await openMenu(p);
    await pressItem(p, menuItem(p, "Account & keys"), "\"Account & keys\" in Home's account panel");
    const manage = p.page.frameLocator(MANAGE_IN_HOME);
    await manage.locator("#view-manage:not([hidden])").waitFor({ state: "visible", timeout: T });
    return manage;
};

await flow("m4-accounts-and-keys", async (r) => {
    const p = await walletMember("one");
    let shown = {};
    await measure(r, p, {
        act: async () => {
            const manage = await toManage(p);
            shown = { at: new URL(p.page.url()).pathname, names: (await manage.locator("#view-manage").innerText()).includes(p.name), frames: p.page.url() };
            // The way back is the browser's: the accounts' page is a place of Home's, and the wallet is the place before it.
            await p.page.goBack({ waitUntil: "commit" });
            await arrived(p, wallet);
        },
        end: { host: homeApp, as: p.name, app: wallet },
        back: false,
    });
    expect(r, shown.at === "/@supervisor/" && shown.names, `the accounts' page was shown at ${shown.at}, ${shown.names ? "naming" : "NOT naming"} ${p.name}`);
});

await flow("f3-open-deep", async (r) => {
    // (This visitor has pressed an account on the sign-in page since signing up: no word of an
    // earlier choice is left with the vault for this entry to use up.)
    const p = await walletMember("one");
    await sessionGone(p, wallet);
    await measure(r, p, {
        act: async () => {
            await typed(p, `${WALLET}${DEEP}`);
            await arrived(p, wallet);
        },
        end: { host: wallet, as: p.name, path: DEEP },
        back: false,
    });
});

// HOME'S "SIGN OUT" IS NOT AN APP'S OLD "LOG OUT": it takes the account out of EVERY app on this browser (Home's
// session, the wallet's host's), and the way back is the accounts' "Log in as <the account>", with the passkey.

/** The accounts, as they are for an account that signed out: "Log in as <name>". */
const LOG_IN_AS = (name) => `#view-account:not([hidden]) #acct-list button:has-text("Log in as ${name}")`;
/**
 * A LOG-IN AT AN APP'S ADDRESS WHILE HOME IS NOBODY'S LEAVES HOME NOBODY'S (gofractally/psibase#2923): the round enters
 * the app's own host, and Home, which then shows the app, was not signed in by it. TODAY'S STATE IS HELD EXACTLY (Home's
 * bar names nobody, Home's session is nobody's, and the wallet's page in it names the account), so that the day it is
 * mended the row goes red and is turned to the WANTED form: `end: { host: homeApp, as: name, app: wallet }`, with the
 * names for Back, and no note.
 */
const homeStillNobodys = async (r, p, name) => {
    // (An app's page names who is signed in a moment after it loads.)
    const at = await showsWithin(p, name, 30000);
    const homeIs = await sessionAt(p, homeApp);
    expect(r, at.kind === "app" && !at.who && !homeIs && at.within === name, `Home's bar names ${at.who || "nobody"}, Home's session is ${homeIs ?? "nobody's"} and the wallet's page in it names ${at.within || "nobody"}: #2923 is as it was only while the bar names nobody and the wallet's page ${name}`);
    note(r, `WANTED: Home, as ${name}. TODAY (#2923): Home's bar names nobody while the wallet's page in it names ${name}`);
};

await flow("e4-sign-out", async (r) => {
    const p = await walletMember("one");
    await measure(r, p, {
        act: async () => {
            await signOutByMenu(p);
            await p.page.waitForSelector(HOME_WELCOME, { timeout: T });
        },
        end: { welcome: true, hosts: [homeApp, wallet] },
        // Nothing the browser kept of the account's pages names it again: its entries lead to the accounts.
        back: { allow: ["log-in-as", "first-screen"], never: [p.name] },
    });
    p.signedOut = true;
});

await flow("a-after-sign-out-open", async (r) => {
    const p = await signedOutByHome("one");
    await p.page.goto("about:blank");
    await measure(r, p, {
        act: async () => {
            await typed(p, `${WALLET}/`);
            await p.page.waitForSelector(LOG_IN_AS(p.name), { timeout: T });
        },
        end: { signIn: "log-in-as", host: wallet },
        back: false,
    });
});

await flow("a-after-sign-out-log-in", async (r) => {
    const p = await signedOutByHome("one");
    await typed(p, `${WALLET}/`);
    await p.page.waitForSelector(LOG_IN_AS(p.name), { timeout: T });
    await measure(r, p, {
        act: async () => {
            await press(p, LOG_IN_AS(p.name));
            await arrived(p, wallet);
            // (Where the round ends, before Back is walked from it.)
            await homeStillNobodys(r, p, p.name);
        },
        // HELD: the wallet's own host is the account's, and the wallet's page in Home names it. NOT HELD, AND NOTED: who
        // Home's bar names (`homeStillNobodys`).
        end: { host: wallet, as: p.name, barMayDiffer: true },
        back: {},
    });
    // The visitor's own way to have Home signed in too, which the flows after this one begin from.
    await signInHome(p, p.name);
    p.signedOut = false;
});

await flow("a-after-sign-out-not-now", async (r) => {
    V.one && (V.one.signedOut = false);
    const p = await signedOutByHome("one");
    await typed(p, `${WALLET}/`);
    await p.page.waitForSelector(LOG_IN_AS(p.name), { timeout: T });
    await measure(r, p, {
        act: async () => {
            await press(p, '#acct-below button:has-text("Not now")');
            await p.page.waitForURL((u) => u.host === `${home}.${root}`, { timeout: T });
            await settle(p, 3000);
        },
        end: { host: home, public: true },
        back: { allow: ["log-in-as", "first-screen"], never: [p.name] },
    });
});

// ---- V2: signs up on the way to a page inside the wallet; makes and switches between accounts.

await flow("f1-signup-deep", async (r) => {
    const p = await fresh("two");
    p.name = newName("fb");
    let told;
    await measure(r, p, {
        act: async () => {
            await typed(p, `${WALLET}${DEEP}`);
            await welcome(p.page);
            await press(p, PROVIDER);
            await signUpFrom(p, p.name);
            told = p.nav.map((n) => new URL(n.url)).find((u) => u.host === `x-signup.${root}` && u.pathname === "/");
        },
        // THE SIGN-UP ENDS IN HOME, WHICH SHOWS THE PAGE THAT WAS ASKED FOR: the wallet's, in Home's frame.
        end: { host: homeApp, as: p.name, app: wallet, path: DEEP },
        back: { names: [p.name] },
    });
    // The page that was asked for is told to the sign-up service's first page (for its "Not now", and for Home at the end).
    expect(r, told?.searchParams.get("app") === wallet && told.searchParams.get("path") === DEEP, `the sign-up service was told ${told?.search ?? "nothing"} of where the visitor was going`);
});

await flow("d4-new-provider", async (r) => {
    const p = await walletMember("two");
    const second = newName("fc");
    await measure(r, p, {
        act: async () => {
            await toChooser(p);
            await press(p, '#acct-list button[data-signup="provider"]');
            await signUpFrom(p, second);
        },
        // THE SIGN-UP ENDS IN HOME, AS THE NEW ACCOUNT, SHOWING THE WALLET, which the visitor had open when the round
        // began: Home's account is the account of every app in it.
        end: { host: homeApp, as: second, app: wallet },
        back: { names: [second] },
    });
    // The new account is then chosen for the wallet's OWN HOST too, which the sign-up did not enter: what the flows
    // after this one begin from (Home and the wallet's host each entered as both accounts).
    await enterAs(p, wallet, second);
    p.second = second;
});

await flow("d4-switch-listed", async (r) => {
    const p = await pairMember("two");
    const at = await showsAccount(p, p.second);
    if (at.who !== p.second) throw new Error(`to begin with, the wallet shows ${at.says} and not ${p.second}`);
    let asked;
    let opened;
    let mark;
    let stayed;
    let before;
    let after;
    let sent;
    let sentIn;
    let said;
    await measure(r, p, {
        act: async () => {
            mark = await markDocument(p);
            opened = await switchInWindow(p, p.name);
            asked = await switchQuestion(p, T, opened);
            asked.address = opened.url();
            // Nothing is changed by being asked.
            asked.session = await sessionAt(p, homeApp);
            await pressSwitch(p, true, opened);
            p.pressedAt = Date.now();
            asked.closed = await closed(opened);
            // THE WALLET'S PAGE FOLLOWS WITHOUT LOADING AGAIN: it shows the new account, and it is the document it was.
            asked.took = await shownAfter(p, p.name);
            stayed = await documentMark(p);
            // A TRANSFER MADE NOW IS THE NEW ACCOUNT'S: its balances move, and the wallet's plugin says they are its own.
            // (By the wallet's own "Send", in its page in Home's frame, under the document of Home's that was never
            // loaded again; that document is checked once more when the transfer is out.)
            before = await walletBalances(p);
            await p.page.evaluate(() => void (window.__flowsStayed = "send"));
            const view = pageOf(p, wallet);
            const send = view.locator('a[href="/send"] >> visible=true').first();
            await inView(p, send, "the wallet's \"Send\"");
            await send.click({ timeout: T });
            await view.locator("#send-to").waitFor({ state: "visible", timeout: T });
            await view.locator("#send-to").fill("prod");
            await view.locator("#send-amount").fill("1");
            const submit = view.locator('form button[type="submit"]:not([disabled])').first();
            await inView(p, submit, "the wallet's button that sends");
            await submit.click({ timeout: T });
            sent = await until(() => !!pageOf(p, wallet).at()?.pathname.startsWith("/token/"), 60000);
            after = await walletBalances(p);
            sentIn = await p.page.evaluate(() => window.__flowsStayed).catch(() => undefined);
            said = (await view.locator("body").innerText({ timeout: 3000 }).catch(() => "")).replace(/\s+/g, " ").trim().slice(0, 160);
        },
        end: { host: homeApp, as: p.name, app: wallet },
        back: { names: [p.name] },
    });
    const host = `${homeApp}.${root.replace(/:\d+$/, "")}`;
    expect(r, !!asked, "the switching page did not ask");
    if (!asked) return;
    expect(r, asked.title === `Switch account on ${host}?`, `the question is "${asked.title}"`);
    expect(r, asked.now === p.second && asked.to === p.name, `it says Home is ${asked.now}'s and is to be ${asked.to}'s, and it was ${p.second}'s and ${p.name} was pressed`);
    expect(r, asked.stay === `Stay as ${p.second}` && asked.go === `Switch to ${p.name}`, `its controls are "${asked.stay}" and "${asked.go}"`);
    expect(r, asked.box === `Don't ask again for ${host}` && asked.ticked === false, `its box is "${asked.box}", ${asked.ticked ? "ticked" : "not ticked"} to begin with`);
    expect(r, asked.active === false, "\"Switch to\" was active as soon as the page was shown");
    expect(r, asked.session === p.second, `while the page asked, Home's session was ${asked.session}'s`);
    // In a window of its own, at the switching page, with names and a one-use value in its address and nothing else.
    const address = new URL(asked.address);
    expect(r, `${address.host}${address.pathname}` === `supervisor.${root}/switch.html` && [...address.searchParams.keys()].join(",") === "app,account,path,n,popup", `the window was opened at ${asked.address}`);
    expect(r, asked.closed, "the window did not close when the switch was made");
    expect(r, r.loads === 0, `the tab loaded ${r.loads} document(s) for the switch: ${r.route}`);
    expect(r, stayed === mark, `Home's page is not the document it was before the switch (${mark} / ${stayed})`);
    expect(r, asked.took !== undefined, `Home, and the wallet's page in it, did not come to show ${p.name} by themselves`);
    // (At once, on the window's word: not when the page next looks, which is half a minute later.)
    expect(r, asked.took === undefined || asked.took < 10000, `Home and the wallet's page in it took ${asked.took} ms to show ${p.name}`);
    if (asked.took !== undefined) r.took = `${asked.took} ms from "Switch to" to the page showing the account`;
    expect(r, (await fastFor(p, homeApp)) === true, "the box was ticked and the supervisor kept no word of it for Home");
    // The node took the switch by `mode=switch` (303, to Home's host and no other), in either kind of browser: no entering page is gone by.
    const posted = p.entered.map((e) => `${label(e.url)} ${e.status}${e.switch ? " mode=switch" : ""}`).join(", ");
    expect(r, p.entered.length === 1 && new URL(p.entered[0].url).host === `${homeApp}.${root}` && p.entered[0].status === 303 && p.entered[0].switch === true, `the session was posted: ${posted || "nowhere"}`);
    expect(r, sent, `the transfer was not sent: the page shows "${said}"`);
    expect(r, sentIn === "send", "Home's page was loaded again between the switch and the transfer");
    expect(r, before?.user === p.name && after?.user === p.name, `the wallet's plugin acts as ${before?.user}, then ${after?.user}, and Home was switched to ${p.name}`);
    expect(r, before?.lines !== after?.lines, `${p.name}'s balances did not move: ${before?.lines}`);
    await typed(p, `${WALLET}/`);
    await arrived(p, wallet);
});

await flow("d4-switch-fast", async (r) => {
    const p = await pairMember("two");
    const from = await sessionAt(p, homeApp);
    if (from !== p.name || !(await fastFor(p, homeApp))) throw new Error(`to begin with, Home is ${from}'s and "Don't ask again" is ${(await fastFor(p, homeApp)) ? "set" : "not set"}: d4-switch-listed leaves it ${p.name}'s, with the box set`);
    const shown = await showsAccount(p, p.name);
    if (shown.who !== p.name) throw new Error(`to begin with, the wallet shows ${shown.says}`);
    let mark;
    let after;
    let took;
    let shut;
    await measure(r, p, {
        act: async () => {
            mark = await markDocument(p);
            const opened = await switchInWindow(p, p.second);
            shut = await closed(opened);
            took = await shownAfter(p, p.second);
            after = await documentMark(p);
        },
        end: { host: homeApp, as: p.second, app: wallet },
        back: { names: [p.second] },
    });
    const said = switchSaid(p);
    const host = `${homeApp}.${root.replace(/:\d+$/, "")}`;
    expect(r, shut, "the window did not close by itself");
    expect(r, !said.includes("asked"), `the switching page asked, with "Don't ask again" set and the window opened by Home's own page: it showed ${said.join(" | ")}`);
    expect(r, said.includes(`says Switching to ${p.second} on ${host}\u2026`), `the window did not say what it was doing: it showed ${said.join(" | ") || "nothing"}`);
    expect(r, r.loads === 0 && after === mark, `Home's page loaded again (${r.loads} loads; ${r.route})`);
    expect(r, took !== undefined, `Home, and the wallet's page in it, did not come to show ${p.second} by themselves`);
    expect(r, took === undefined || took < 10000, `Home and the wallet's page in it took ${took} ms to show ${p.second}`);
    if (took !== undefined) r.took = `${took} ms from the press in Home's account panel, in a window of its own (of which the window shows "Switching to ..." for 1500 ms)`;
});

// THE BROWSER GIVES NO WINDOW (a blocker, an embedded browser): `window.open` answers nothing, and
// the switch is made by the switching page in the tab itself, as before there was a window.
await flow("d4-switch-blocked", async (r) => {
    const p = await pairMember("two");
    const from = await sessionAt(p, homeApp);
    const to = from === p.name ? p.second : p.name;
    if (!from || !(await fastFor(p, homeApp))) throw new Error(`to begin with, Home is ${from ?? "nobody"}'s and "Don't ask again" is not set`);
    const shown = await showsAccount(p, from);
    if (shown.who !== from) throw new Error(`to begin with, the wallet shows ${shown.says}`);
    let took;
    await measure(r, p, {
        act: async () => {
            await p.page.evaluate(() => (window.open = () => null));
            await switchByMenu(p, to);
            p.pressedAt = Date.now();
            await p.page.waitForURL((u) => u.pathname === "/switch.html", { timeout: T });
            await arrived(p, wallet);
            took = await shownAfter(p, to);
        },
        end: { host: homeApp, as: to, app: wallet },
        back: { names: [to] },
    });
    const said = switchSaid(p);
    expect(r, r.route.startsWith("supervisor/switch.html") && !r.route.includes("sign-in.html"), `the route does not go by the switching page alone: ${r.route}`);
    expect(r, p.windows.every((w) => w.isClosed()), "a window was opened although the browser gave none");
    expect(r, !said.includes("asked"), `the switching page asked, with "Don't ask again" set and the visitor's own press: it showed ${said.join(" | ")}`);
    if (took !== undefined) r.took = `${took} ms from the press in Home's account panel, by the switching page in the tab itself (of which it shows "Switching to ..." for 1500 ms)`;
});

// THE SIGN-IN PAGE'S OWN ADDRESS FOR A SWITCH used to enter the app as the account it named with no
// question, whoever navigated there. It now sends the visit to the switching page, which asks.
await flow("d4-switch-old-address", async (r) => {
    const p = await pairMember("two");
    const from = await sessionAt(p, homeApp);
    const to = from === p.name ? p.second : p.name;
    if (!from || !(await fastFor(p, homeApp))) throw new Error(`to begin with, Home is ${from ?? "nobody"}'s and "Don't ask again" is not set`);
    const address = `${SIGN_IN}?${new URLSearchParams({ step: "account", switch: to, app: homeApp, path: `/@${wallet}/` })}`;
    let asked;
    await measure(r, p, {
        act: async () => {
            // The page's own script, with no press (after seven seconds left alone: see d4-switch-by-script).
            await p.page.evaluate((go) => void setTimeout(() => window.location.assign(go), 7000), address);
            await new Promise((later) => setTimeout(later, 8000));
            asked = await switchQuestion(p).catch(() => undefined);
            if (!asked) return;
            asked.session = await sessionAt(p, homeApp);
            await pressSwitch(p);
            await arrived(p, wallet);
        },
        end: { host: homeApp, as: to, app: wallet },
        back: { names: [to] },
    });
    expect(r, !!asked, `the sign-in page's address for a switch did not lead to the question: Home's session is ${await sessionAt(p, homeApp)}'s and the tab is at ${label(p.page.url())}`);
    if (!asked) return;
    expect(r, asked.now === from && asked.to === to && asked.session === from, `it asked to switch ${asked.now} to ${asked.to}, with the session ${asked.session}'s`);
    expect(r, r.route.startsWith("supervisor/sign-in.html > supervisor/switch.html"), `the route is ${r.route}`);
});

await flow("d4-switch-by-script", async (r) => {
    const p = await pairMember("two");
    const from = await sessionAt(p, homeApp);
    const to = from === p.name ? p.second : p.name;
    if (!from || !(await fastFor(p, homeApp))) throw new Error(`to begin with, Home is ${from ?? "nobody"}'s and "Don't ask again" is not set`);
    const address = `${S}://supervisor.${root}/switch.html?${new URLSearchParams({ app: homeApp, account: to, path: `/@${wallet}/`, n: `${rand()}${rand()}` })}`;
    let asked;
    await measure(r, p, {
        act: async () => {
            // The page's own script, with no press: as an app that would switch its visitor by itself.
            // (After seven seconds in which this test leaves the page alone: a browser takes what a
            // script does within five seconds of a press for the visitor's doing, and everything
            // a test runs or looks for in a page counts as a press there.)
            await p.page.evaluate((go) => void setTimeout(() => window.location.assign(go), 7000), address);
            await new Promise((later) => setTimeout(later, 8000));
            asked = await switchQuestion(p);
            asked.mark = await p.page.evaluate(() => performance.getEntriesByType("navigation")[0].serverTiming.map((e) => e.name));
            asked.session = await sessionAt(p, homeApp);
            await press(p, "#ask-stay");
            await arrived(p, wallet);
        },
        end: { host: homeApp, as: from, app: wallet },
        back: { names: [from] },
    });
    expect(r, !!asked, "the switching page went on by itself for a navigation nobody pressed for");
    if (!asked) return;
    expect(r, !asked.mark.includes("psibase-visitor"), `the navigation a script started carried the visitor's mark (${asked.mark})`);
    expect(r, asked.ticked === true, "the box was not shown as set");
    expect(r, asked.now === from && asked.to === to && asked.session === from, `it asked to switch ${asked.now} to ${asked.to}, with the session ${asked.session}'s`);
    expect(r, (await fastFor(p, homeApp)) === true, "\"Stay\" changed the box");
    // THE SAME ADDRESS AGAIN, now by a navigation that carries the visitor's mark: it was used, so
    // it asks, and nothing is switched. The node gives the mark to a navigation the browser says the
    // visitor started (Sec-Fetch-User) FROM A PAGE OF THIS NETWORK (Sec-Fetch-Site same-origin or
    // same-site), so the visit is a real press on a button in the wallet's own page, whose handler
    // navigates. (The tab is taken to the wallet first: the walk Back above has left it wherever
    // Back rests, which may be the provider's page, and a visit from there is cross-site and is
    // rightly not marked. And in the place of the wallet's page, so that the tab's history keeps
    // no visit to the switching page that the flows after this one would go Back to.)
    await typed(p, `${WALLET}/`);
    await arrived(p, wallet);
    await p.page.evaluate((go) => {
        const visit = document.createElement("button");
        visit.id = "flows-visit";
        visit.textContent = "visit";
        visit.style.cssText = "position:fixed;left:0;top:0;z-index:2147483647";
        visit.addEventListener("click", () => window.location.replace(go));
        document.body.append(visit);
    }, address);
    await p.page.click("#flows-visit");
    const again = await switchQuestion(p).catch(() => undefined);
    const mark = await p.page.evaluate(() => performance.getEntriesByType("navigation")[0].serverTiming.map((e) => e.name)).catch(() => []);
    expect(r, mark.includes("psibase-visitor"), `this second visit does not carry the visitor's mark (${mark}), so it shows nothing about an address being good once`);
    expect(r, !!again, `the address was shown again and the page did not ask: the tab is at ${label(p.page.url())}`);
    await p.page.reload();
    expect(r, !!(await switchQuestion(p).catch(() => undefined)), "reloaded, the page did not ask");
    expect(r, (await sessionAt(p, homeApp)) === from, `Home's session is now ${await sessionAt(p, homeApp)}'s`);
    await p.page.evaluate((go) => window.location.replace(go), `${WALLET}/`);
    await arrived(p, wallet);
});

await flow("m4-fast-switching", async (r) => {
    const p = await pairMember("two");
    const from = await sessionAt(p, homeApp);
    const to = from === p.name ? p.second : p.name;
    if (!from || !(await fastFor(p, homeApp))) throw new Error(`to begin with, Home is ${from ?? "nobody"}'s and "Don't ask again" is not set`);
    const host = `${homeApp}.${root.replace(/:\d+$/, "")}`;
    let listed;
    let asked;
    await measure(r, p, {
        act: async () => {
            const manage = await toManage(p);
            const panel = manage.locator('[data-testid="fast-switching"]');
            listed = { title: await panel.locator(".si-label").innerText().catch(() => ""), apps: await panel.locator("[data-app]").evaluateAll((rows) => rows.map((row) => row.querySelector("span")?.textContent ?? "")).catch(() => []) };
            await press(p, panel.locator(`[data-app="${homeApp}"] button:has-text("Turn off")`));
            await panel.waitFor({ state: "detached", timeout: T });
            // (Back to the wallet by the browser's Back: the accounts' page is a place of Home's.)
            await p.page.goBack({ waitUntil: "commit" });
            await arrived(p, wallet);
            const opened = await switchInWindow(p, to);
            asked = await switchQuestion(p, 8000, opened).catch(() => undefined);
            if (asked) await pressSwitch(p, undefined, opened);
            await closed(opened);
            await shownAfter(p, to);
        },
        end: { host: homeApp, as: to, app: wallet },
        back: { names: [to], allow: ["manage"] },
    });
    expect(r, listed?.title === "Fast account switching" && listed.apps.length === 1 && listed.apps[0] === host, `the accounts' page lists ${JSON.stringify(listed)} under "Fast account switching", and Home is the one app with the box set`);
    expect(r, !!asked, "with fast switching turned off for Home, the next switch did not ask");
    expect(r, asked?.ticked === false, "the box was still shown as set");
    expect(r, (await fastFor(p, homeApp)) === false, "the supervisor still keeps Home as an app that switches without asking");
});

// THE VISITOR CLOSES THE WINDOW THAT ASKS: nothing is changed, the page shows who it showed, and a
// switch made after that works.
await flow("d4-switch-closed", async (r) => {
    const p = await pairMember("two");
    const from = await sessionAt(p, homeApp);
    const to = from === p.name ? p.second : p.name;
    if (!from || (await fastFor(p, homeApp))) throw new Error(`to begin with, Home is ${from ?? "nobody"}'s and "Don't ask again" is ${(await fastFor(p, homeApp)) ? "set" : "not set"}: m4-fast-switching leaves it not set`);
    const shown = await showsAccount(p, from);
    if (shown.who !== from) throw new Error(`to begin with, the wallet shows ${shown.says}`);
    const seen = {};
    let mark;
    let after;
    await measure(r, p, {
        act: async () => {
            mark = await markDocument(p);
            const first = await switchInWindow(p, to);
            seen.asked = !!(await switchQuestion(p, T, first).catch(() => undefined));
            await first.close();
            await p.page.waitForTimeout(2500);
            seen.session = await sessionAt(p, homeApp);
            seen.shows = (await where(p)).who;
            const second = await switchInWindow(p, to);
            await switchQuestion(p, T, second);
            await pressSwitch(p, undefined, second);
            await closed(second);
            seen.took = await shownAfter(p, to);
            after = await documentMark(p);
        },
        end: { host: homeApp, as: to, app: wallet },
        // (The tab went nowhere in this round, so Back is what it was before it: the flows before this one say what.)
        back: false,
    });
    expect(r, seen.asked, "the first window did not ask");
    expect(r, seen.session === from && seen.shows === from, `after the window was closed Home's session is ${seen.session}'s and its page shows ${seen.shows}: it was ${from}'s`);
    expect(r, seen.took !== undefined, `the switch made after that did not bring the page to show ${to}`);
    expect(r, r.loads === 0 && after === mark, `Home's page loaded again (${r.loads} loads; ${r.route})`);
});

await flow("d4-switch-back", async (r) => {
    const p = await pairMember("two");
    await measure(r, p, {
        act: async () => {
            await toChooser(p);
            await continueAs(p, p.second);
            await arrived(p, wallet);
        },
        end: { host: homeApp, as: p.second, app: wallet },
        back: { names: [p.second] },
    });
});

// A TAB THAT STILL SHOWS THE ACCOUNT FROM BEFORE (gofractally/psibase#2390): the wallet is switched
// to the other account in the visitor's tab, and a second tab, which was told the first account
// and has not loaded again, calls the wallet's plugin through `account.call`. The call names the
// account that tab was shown, and is refused; the tab's listeners are told who it is now. (The
// second tab is a page at the wallet's origin with no script of the wallet's, WALLET_BARE, in
// which the library is loaded: it does not load itself again when the account changes, as the
// wallet's own pages do: so the call is really made by a page that is behind.)
await flow("x4-stale-tab-call", async (r) => {
    const p = await pairMember("two");
    r.p = p;
    const stale = await p.context.newPage();
    try {
        await stale.goto(WALLET_BARE);
        const shown = await stale.evaluate(async () => {
            window.lib = await import("/common/common-lib.js");
            window.told = [];
            window.lib.account.on("change", (who) => window.told.push(who));
            return window.lib.account.ready;
        });
        if (shown !== p.name && shown !== p.second) throw new Error(`the second tab was told ${shown}, which is neither of the wallet's two accounts`);
        const other = shown === p.name ? p.second : p.name;
        // The first tab switches THE WALLET'S OWN HOST, by the sign-in page's address for it, which leads to the switching
        // page's question. (It ends in Home, whose own account is another matter: the tab that is behind is a page at
        // the wallet's origin, and what it is behind is the wallet's host.)
        await switchByAddress(p, await stale.evaluate((to) => window.lib.account.links.switchTo(to, "/"), other));
        const now = await sessionAt(p, wallet);
        if (now !== other) throw new Error(`the first tab did not switch the wallet's host: its session is ${now ?? "nobody's"}`);
        // The supervisor's frame under the second tab has heard of it (or, kept apart, has not: said below).
        const heard = await stale
            .waitForFunction((to) => window.lib.clientPlugin().state().user === to, other, { timeout: 15000 })
            .then(() => true, () => false);
        const got = await stale.evaluate(async () => {
            const before = window.lib.account.current;
            try {
                // A command, which ends in a transaction: where the tab's frame has not heard of the
                // switch (as Safari) it is the signing that refuses it. (What it asks for is what a
                // new account has already: the network's token, accepted. Nothing would change.)
                const value = await window.lib.account.call("tokens", "set_token_state", { token: 1, state: "accept" });
                return { before, made: true, value: JSON.stringify(value).slice(0, 80) };
            } catch (e) {
                return { before, name: e.name, code: e.code ?? e.cause?.code, why: e.cause?.message, expected: e.expected, current: e.current, message: e.message, now: window.lib.account.current, told: window.told };
            }
        });
        r.loads = 0;
        r.passkey = 0;
        r.presses = 0;
        r.route = `second tab shown ${shown === p.name ? "the first account" : "the second"}; its frame ${heard ? "heard of the switch" : "did not hear of the switch"}; the call: ${got.made ? `MADE (${got.value})` : `${got.name}${got.code ? ` (${got.code}${got.why ? `: ${got.why}` : ""})` : ""}: "${got.message}"`}`;
        expect(r, got.before === shown, `before the call the second tab's account.current was ${got.before}, and it was shown ${shown}`);
        expect(r, !got.made, `the call was made, as a tab that shows ${shown} while the wallet is ${other}'s`);
        if (!got.made) {
            expect(r, got.name === "AccountChangedError", `the call failed as ${got.name} (${got.message}), not as an account's change`);
            expect(r, got.expected === shown && got.current === other, `the error names ${got.expected} > ${got.current}, not ${shown} > ${other}`);
            expect(r, got.message === `You are now signed in as ${other}. Nothing was done.`, `the error says "${got.message}"`);
            expect(r, got.now === other && got.told?.at(-1) === other, `the tab was not told of the change: account.current ${got.now}, listeners ${JSON.stringify(got.told)}`);
        }
        r.end = r.fails.length ? "FAIL" : "ok";
    } finally {
        await stale.close().catch(() => undefined);
    }
});

// AS A PERSON MEETS IT (gofractally/psibase#2390), IN HOME: A TAB LEFT OPEN DOES NOT STAY BEHIND. The wallet's Send page
// is open in Home in a second tab as one account, with a transfer filled in; the first tab switches Home to the other
// account, by Home's account panel. The second tab, which nobody touches, is told by the supervisor's frame under
// Home's page (common-lib `account`, "change") and shows the other account by itself, the wallet's page in it too: the
// transfer that was filled in as the first account is not kept under the other's name. A transfer filled in and sent
// there afterwards is the account's the tab shows, and the account it showed before sent nothing. (A page that does
// NOT follow, and calls as the account it was shown, is x4-stale-tab-call's. Before gofractally/psibase#2892 this flow
// kept the wallet's own page behind, by keeping from it the word other tabs leave; Home's page is not told that way.)
await flow("x4-other-tab-follows", async (r) => {
    const p = await pairMember("two");
    r.p = p;
    const stale = await p.context.newPage();
    const s = { ...p, page: stale };
    /** The visitor's own tab switches Home to `to`, by Home's account panel: the switching page's window, and its question where it asks. */
    const switchTo = async (to) => {
        await p.page.bringToFront();
        const opened = await switchInWindow(p, to);
        if (await switchQuestion(p, 8000, opened).then(() => true, () => false)) await pressSwitch(p, undefined, opened);
        await closed(opened);
        const at = await showsAccount(p, to);
        if (at.who !== to) throw new Error(`the first tab did not switch to ${to}: it shows ${at.says}`);
    };
    try {
        const shown = await sessionAt(p, homeApp);
        if (shown !== p.name && shown !== p.second) throw new Error(`Home is ${shown}'s, which is neither of its two accounts`);
        const other = shown === p.name ? p.second : p.name;
        const mineBefore = await walletBalances(p);
        await typed(p, `${WALLET}/send`, stale);
        await arrived(s, wallet);
        const form = pageOf(s, wallet);
        await form.locator("#send-to").waitFor({ state: "visible", timeout: T });
        const first = await showsAccount(s, shown);
        if (first.who !== shown) throw new Error(`the second tab shows ${first.says}, not ${shown}`);
        // To an account that is neither of the two: a transfer to oneself would be refused for that alone.
        await form.locator("#send-to").fill("prod");
        await form.locator("#send-amount").fill("1");
        await form.locator('form button[type="submit"]:not([disabled])').first().waitFor({ state: "visible", timeout: T });
        // The documents the second tab loads from here on (its own: the visitor's record is of their first tab).
        const loaded = [];
        stale.on("response", (answer) => {
            const asked = answer.request();
            if (asked.isNavigationRequest() && asked.frame() === stale.mainFrame() && !(answer.status() >= 300 && answer.status() < 400)) loaded.push(asked.url());
        });
        await switchTo(other);
        // The second tab, which nobody touched since: it shows the other account by itself.
        const followed = await showsAccount(s, other, 30000);
        const loads = loaded.length;
        const held = await pageOf(s, wallet).locator("#send-to").inputValue({ timeout: 3000 }).catch(() => undefined);
        r.midway = `after the switch the second tab's bar names ${followed.who || "nobody"}, its wallet page ${followed.within || "nobody"}, and its form holds "${held ?? "nothing"}"`;
        expect(r, followed.kind === "app" && followed.who === other && followed.within === other, `the tab left open shows ${followed.says}, not Home and the wallet as ${other}`);
        expect(r, held !== "prod", `the tab left open names ${followed.who || "nobody"} and still holds the transfer that was filled in as ${shown}`);
        // A transfer filled in and sent there now, by the wallet's own "Send".
        await stale.bringToFront();
        const view = pageOf(s, wallet);
        if (!(await view.locator("#send-to").isVisible().catch(() => false))) {
            const send = view.locator('a[href="/send"] >> visible=true').first();
            await inView(s, send, "the wallet's \"Send\", in the second tab");
            await send.click({ timeout: T });
            await view.locator("#send-to").waitFor({ state: "visible", timeout: T });
        }
        const theirsBefore = await walletBalances(p, stale);
        await view.locator("#send-to").fill("prod");
        await view.locator("#send-amount").fill("1");
        const submit = view.locator('form button[type="submit"]:not([disabled])').first();
        await inView(s, submit, "the wallet's button that sends, in the second tab");
        await submit.click({ timeout: T });
        const sent = await until(() => !!pageOf(s, wallet).at()?.pathname.startsWith("/token/"), 60000);
        const said = sent ? "" : (await view.locator("body").innerText({ timeout: 3000 }).catch(() => "")).replace(/\s+/g, " ").trim().slice(0, 160);
        const theirsAfter = await walletBalances(p, stale);
        await switchTo(shown);
        const mineAfter = await walletBalances(p);
        r.loads = loads;
        r.passkey = 0;
        r.presses = 0;
        r.route = `second tab shown ${shown === p.name ? "the first account" : "the second"}; after the switch in the first tab it shows ${followed.says}; a transfer sent there then was ${theirsAfter.user}'s`;
        expect(r, loads <= mode(r.def.max), `the tab left open loaded ${loads} document(s) to follow, and the design needs ${mode(r.def.max)}: ${loaded.map(label).join(" > ")}`);
        expect(r, sent, `the transfer was not sent from the tab that followed: its page shows "${said}"`);
        expect(r, theirsBefore.user === other && theirsAfter.user === other, `in the tab that followed the wallet's plugin acts as ${theirsBefore.user}, then ${theirsAfter.user}, and Home was switched to ${other}`);
        expect(r, theirsBefore.lines !== theirsAfter.lines, `${other}'s balances did not move: ${theirsBefore.lines}`);
        expect(r, mineBefore.user === shown && mineAfter.user === shown, `the first tab's balances were not read as ${shown}: ${mineBefore.user}, then ${mineAfter.user}`);
        expect(r, mineAfter.lines === mineBefore.lines, `${shown} (shown on the tab when its transfer was filled in) sent something: its balances went from ${mineBefore.lines} to ${mineAfter.lines}`);
        r.end = r.fails.length ? "FAIL" : "ok";
    } finally {
        await stale.close().catch(() => undefined);
        // The visitor's own tab is the one in front again (a passkey is only made in a tab that is).
        await p.page.bringToFront().catch(() => undefined);
    }
});

// THE ACCOUNTS A PAGE MAY LIST TO SWITCH TO (gofractally/psibase#2390): `account.accounts` on a page at the wallet's
// origin is the accounts the WALLET'S HOST has been entered as in this browser, and no others. The visitor has two
// such; a third account is made here from the home page's side, so the browser knows it (and Home, where every
// sign-up ends, is entered as it) and the wallet's host was never entered as it: a page at the wallet's origin must
// not be told its name. (The page is WALLET_BARE, with the library loaded in it: the wallet's own pages are in Home's
// frame, where the account is Home's.)
await flow("x4-accounts-listed", async (r) => {
    // (A visitor of this flow's own: the third account and the visit to the home page are not left
    // in the browser and the history of the visitor the flows around this one walk on with.)
    const p = await pairMember("eight");
    r.p = p;
    const entered = [p.name, p.second];
    const elsewhere = newName("fx");
    await p.page.goto(`${SIGN_IN}?step=account&app=${home}&path=/`);
    await p.page.waitForSelector('#view-account:not([hidden]) #acct-list button[data-signup="provider"]', { timeout: T });
    await p.page.click('#acct-list button[data-signup="provider"]');
    // (Signed in at Home, where its sign-up ends.)
    await signUpFrom(p, elsewhere);
    const bare = await p.context.newPage();
    try {
        await bare.goto(WALLET_BARE);
        const read = await bare.evaluate(async () => {
            const { account } = await import("/common/common-lib.js");
            const told = [];
            account.on("change", (who) => told.push([who, account.accounts]));
            const current = await account.ready;
            // The list is asked for when it is first read, and comes a moment later.
            const end = Date.now() + 15000;
            while (!account.accounts.length && Date.now() < end) await new Promise((done) => setTimeout(done, 200));
            await new Promise((done) => setTimeout(done, 1000));
            return { current, accounts: account.accounts, told };
        });
        r.loads = 0;
        r.passkey = 0;
        r.presses = 0;
        r.route = `the wallet's host as ${read.current}; account.accounts at its origin: ${JSON.stringify(read.accounts)}; in the browser besides: ${elsewhere} (Home's)`;
        expect(r, entered.includes(read.current), `the wallet's host is ${read.current}'s, which is neither of its two accounts`);
        expect(r, read.accounts.length === entered.length && entered.every((name) => read.accounts.includes(name)), `account.accounts is ${JSON.stringify(read.accounts)}, and the wallet's host has been entered as ${JSON.stringify(entered)}`);
        expect(r, !read.accounts.includes(elsewhere), `account.accounts names ${elsewhere}, which the wallet's host was never entered as`);
        expect(r, JSON.stringify(read.told.at(-1)) === JSON.stringify([read.current, read.accounts]), `the listeners were last told ${JSON.stringify(read.told.at(-1))}, not the account with its list`);
        r.end = r.fails.length ? "FAIL" : "ok";
    } finally {
        await bare.close().catch(() => undefined);
        await p.page.bringToFront().catch(() => undefined);
    }
    p.broken = true;
});

// PAGES THAT OPEN THE SWITCHING PAGE'S WINDOW BY THEMSELVES (gofractally/psibase#2390). The window
// acts for the app of the page that opened it, by the origin the browser gives for that page, and
// for no other; and only for an account that app has been entered as. "Don't ask again" is set
// for the wallet throughout, so that a window that went on would switch with no press at all.
// (The page "of the wallet's own" is WALLET_BARE, at the wallet's origin: the wallet's pages are in Home's frame.)
await flow("x4-window-hostile", async (r) => {
    const p = await pairMember("ten");
    r.p = p;
    // A third account, which Home is entered as (its sign-up ends there) and the wallet's host never was.
    const elsewhere = newName("fy");
    await p.page.goto(`${SIGN_IN}?step=account&app=${home}&path=/`);
    await p.page.waitForSelector('#view-account:not([hidden]) #acct-list button[data-signup="provider"]', { timeout: T });
    await p.page.click('#acct-list button[data-signup="provider"]');
    await signUpFrom(p, elsewhere);
    const bare = await p.context.newPage();
    await bare.goto(WALLET_BARE);
    await p.page.bringToFront();
    const from = await sessionAt(p, wallet);
    const to = from === p.name ? p.second : p.name;
    // The box, set by the visitor on a switch of their own (of the wallet's host, by the library's address for it,
    // which asks), and back again: the wallet's host is `from`'s, with the box set.
    for (const [name, tick] of [[to, true], [from, undefined]]) {
        await p.page.goto(await bare.evaluate(async (account) => (await import("/common/common-lib.js")).account.links.switchTo(account, "/"), name));
        await Promise.race([p.page.waitForSelector("#view-ask:not([hidden])", { timeout: T }), arrived(p, wallet, T)]).catch(() => undefined);
        if (await visible(p, "#view-ask:not([hidden])")) await pressSwitch(p, tick);
        await arrived(p, wallet);
    }
    if ((await sessionAt(p, wallet)) !== from || !(await fastFor(p, wallet))) throw new Error(`to begin with, the wallet's host is ${await sessionAt(p, wallet)}'s and the box is ${(await fastFor(p, wallet)) ? "set" : "not set"}`);
    await begin(p);
    /**
     * `tab`'s page opens the switching page's window for the wallet and `account` and answers its
     * hello as the library would (a request that is no request). What the window shows after
     * a while, and whether it is still open.
     */
    const opens = async (tab, account) => {
        const opening = p.context.waitForEvent("page", { timeout: T });
        await tab.evaluate(
            ({ address, n }) => {
                const opened = window.open(`${address}&n=${n}&popup=1`, "_blank", "popup,width=480,height=640");
                window.addEventListener("message", (event) => {
                    if (event.source === opened && event.data?.type === "psibase/switch-hello") opened.postMessage({ type: "psibase/switch-opener", v: 1, n, request: null }, event.origin);
                    if (event.source === opened && event.data?.type === "psibase/switch-outcome") window.__flowsOutcome = event.data.outcome;
                });
            },
            { address: `${S}://supervisor.${root}/switch.html?${new URLSearchParams({ app: wallet, account, path: "/" })}`, n: `${rand()}${rand()}` },
        );
        const opened = await opening;
        await opened.waitForLoadState("domcontentloaded").catch(() => undefined);
        // Long enough for a window that goes on by itself to have done so (it says "Switching to ..." for 1.5 s first).
        await new Promise((later) => setTimeout(later, 6000));
        const shut = opened.isClosed();
        const shows = shut ? "" : (await opened.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").trim();
        const question = shut ? false : await opened.locator("#view-ask:not([hidden])").isVisible().catch(() => false);
        if (!shut) await opened.close();
        return { shut, shows, question, outcome: await tab.evaluate(() => window.__flowsOutcome).catch(() => undefined) };
    };
    try {
        // 1. A page of another app (the home page), for the wallet.
        const other = await p.context.newPage();
        await other.goto(`${HOME}/`);
        const byApp = await opens(other, to);
        expect(r, !byApp.shut && !byApp.question && /cannot switch accounts/.test(byApp.shows), `opened by a page of ${home} for the wallet, the window ${byApp.shut ? "closed by itself" : `shows "${byApp.shows.slice(0, 120)}"`}`);
        expect(r, byApp.outcome === undefined, `the page of ${home} was told "${byApp.outcome}"`);
        expect(r, (await sessionAt(p, wallet)) === from, `a page of ${home} switched the wallet's host to ${await sessionAt(p, wallet)}`);
        await other.close();
        // 2. A page that is not on this network (OUTSIDE_PAGE), for the wallet. NOT WALKED where no such page answers, and said.
        let byOutside = { shows: "(not walked)" };
        const noOutside = await lacking("outside");
        if (noOutside) note(r, `its second part, the window opened by a page that is not on this network, was NOT WALKED: ${noOutside}`);
        else {
            const outside = await p.context.newPage();
            await outside.goto(OUTSIDE).catch(() => undefined);
            byOutside = await opens(outside, to);
            expect(r, !byOutside.shut && !byOutside.question && /cannot switch accounts/.test(byOutside.shows), `opened by a page that is not on this network (${new URL(outside.url()).origin}), the window ${byOutside.shut ? "closed by itself" : `shows "${byOutside.shows.slice(0, 120)}"`}`);
            expect(r, byOutside.outcome === undefined, `the page outside the network was told "${byOutside.outcome}"`);
            expect(r, (await sessionAt(p, wallet)) === from, `a page outside the network switched the wallet's host to ${await sessionAt(p, wallet)}`);
            await outside.close();
        }
        // 3. A page at the wallet's own origin, for an account the browser holds and the wallet's host was never
        //    entered as: no question and no switch; the window hands the round back and closes.
        await bare.evaluate(() => void (window.__flowsStayed = "bare"));
        const never = await opens(bare, elsewhere);
        expect(r, never.shut && never.outcome === "fallback", `opened by a page at the wallet's origin for ${elsewhere}, which its host was never entered as, the window ${never.shut ? `closed, saying "${never.outcome}"` : `shows "${never.shows.slice(0, 120)}"`}`);
        expect(r, (await sessionAt(p, wallet)) === from, `the wallet's host was switched to ${await sessionAt(p, wallet)}, an account it was never entered as`);
        expect(r, (await bare.evaluate(() => window.__flowsStayed).catch(() => undefined)) === "bare", "the page at the wallet's origin loaded again");
        r.loads = p.nav.filter((n) => !n.redirect).length;
        r.passkey = 0;
        r.presses = 0;
        r.route = `the wallet's host stays ${from}'s; a page of ${home}: "${byApp.shows.slice(0, 60)}"; a page outside: "${byOutside.shows.slice(0, 60)}"; for ${elsewhere}: ${never.outcome}`;
        r.end = r.fails.length ? "FAIL" : "ok";
    } finally {
        await bare.close().catch(() => undefined);
        await p.page.bringToFront().catch(() => undefined);
    }
    p.broken = true;
});

// ---- V9: the Bitcoin app, another app that is used in Home (gofractally/psibase#2892). IT IS NOT IN THE NETWORK'S
// DEFAULT PACKAGES: its flows are walked where the walk is told the chain has it (`needs: "bitcoin"`, BITCOIN_APP).

/**
 * A visitor signed up on the way to the Bitcoin app, resting in Home on it as their account. The sign-up ends in Home;
 * then the Bitcoin app's own address, typed: its host asks which account it is to see, the first time ("Continue as"),
 * and the tab ends in Home showing the app.
 */
const bitcoinMember = async (key) => {
    let p = V[key];
    if (!p || p.broken || !p.name) {
        p = await fresh(key);
        p.name = newName("fw");
        await typed(p, `${BITCOIN}/`);
        await welcome(p.page);
        await press(p, PROVIDER);
        await signUpFrom(p, p.name);
    }
    await typed(p, `${BITCOIN}/`);
    const choice = `#view-account:not([hidden]) #acct-list button:has-text("Continue as ${p.name}")`;
    await until(async () => (await visible(p, choice)) || (await shownInHome(p, bitcoin)), 60000);
    if (await visible(p, choice)) await p.page.click(choice);
    await arrived(p, bitcoin);
    return p;
};

// (THE FLOW `w3-btcwallet-sign-in` IS GONE with what it walked: the Bitcoin wallet's own "Sign in" button, on a page of
// it left open at the top of a tab while its host's session ran out. Since gofractally/psibase#2892 the app's page is
// in Home's frame, where who is signed in is Home's word and not the session of the app's own host: a session of that
// host that runs out under the page changes nothing the visitor sees, and the bar's button is the one way in.)

await flow("w4-bitcoin-switch", async (r) => {
    const p = await bitcoinMember("nine");
    if (!p.second) {
        // A second account, made from Home's account panel through the provider: Home is the new account's then.
        p.second = newName("fv");
        await toChooser(p);
        await p.page.waitForSelector('#view-account:not([hidden]) #acct-list button[data-signup="provider"]', { timeout: T });
        await press(p, '#acct-list button[data-signup="provider"]');
        await signUpFrom(p, p.second);
        await typed(p, `${BITCOIN}/`);
        await arrived(p, bitcoin);
    }
    const from = await sessionAt(p, homeApp);
    const to = from === p.name ? p.second : p.name;
    const shown = await showsAccount(p, from);
    if (!from || shown.who !== from) throw new Error(`to begin with, Home is ${from ?? "nobody"}'s and shows ${shown.says}`);
    let asked;
    await measure(r, p, {
        act: async () => {
            const opened = await switchInWindow(p, to);
            asked = await switchQuestion(p, T, opened);
            await pressSwitch(p, undefined, opened);
            await closed(opened);
            await shownAfter(p, to);
        },
        end: { host: homeApp, as: to, app: bitcoin },
        back: { names: [to] },
    });
    const host = `${homeApp}.${root.replace(/:\d+$/, "")}`;
    expect(r, asked?.title === `Switch account on ${host}?` && asked.now === from && asked.to === to, `the switching page asked ${JSON.stringify(asked)}`);
    expect(r, r.window === 1 && r.route.includes("in a window of its own: supervisor/switch.html"), `the switching page was not opened in a window of its own: ${r.route}`);
});

// ---- V3: signs up from the public home page.

await flow("b1-signin-button", async (r) => {
    const p = await fresh("three");
    p.name = newName("fe");
    await landing(p);
    await measure(r, p, {
        act: async () => {
            await p.page.click('#landing a[data-sign-in]:has-text("Sign in") >> visible=true');
            await welcome(p.page);
            await press(p, PROVIDER);
            await signUpFrom(p, p.name);
        },
        // (Home, the app, where every sign-up ends: before gofractally/psibase#2532 it was the home page the button is on.)
        end: { host: homeApp, as: p.name },
        back: { names: [p.name] },
    });
    // The front page, opened after that, has the account's mark; its host has no session, and is asked for none.
    await p.page.goto(`${HOME}/`);
    const there = await showsAccount(p, p.name);
    expect(r, there.who === p.name && !(await sessionAt(p, home)), `the front page, opened after the sign-up, shows ${there.says} (session: ${(await sessionAt(p, home)) ?? "nobody's"})`);
});

await flow("b4-open", async (r) => {
    const p = await homeMember("three");
    await p.page.goto("about:blank");
    await measure(r, p, {
        act: async () => {
            await p.page.goto(`${HOME}/`);
            await settle(p);
        },
        end: { host: home, public: true, front: p.name },
        back: false,
    });
});

await flow("a2-open", async (r) => {
    const p = await homeMember("three");
    await p.page.goto("about:blank");
    await measure(r, p, {
        act: async () => {
            await typed(p, `${WALLET}/`);
            await arrived(p, wallet);
        },
        end: { host: wallet, as: p.name },
        back: { names: [p.name] },
    });
});

await flow("a3-declined", async (r) => {
    const p = await homeMember("three");
    await sessionGone(p, wallet);
    // With the account's keys under the wallet's pages nothing would be asked: they are deleted, as
    // when the browser clears that storage, so that this entry has to fetch them.
    await dropGrantsUnder(p, WALLET);
    p.decline = true;
    try {
        await measure(r, p, {
            act: async () => {
                await typed(p, `${WALLET}/`);
                await p.page.waitForURL((u) => u.host === `vault.${root}` && u.pathname === "/grant.html", { timeout: T });
                await p.page.waitForSelector('#view-account:not([hidden]) #acct-list button:has-text("Continue as")', { timeout: T });
            },
            end: { signIn: "chooser", host: wallet },
            back: { allow: ["chooser"], names: [p.name] },
        });
    } finally {
        p.decline = false;
    }
});

// ---- V4: signs up from the network's own host; later signs out of the browser and logs in by name.

await flow("c1-create-button", async (r) => {
    const p = await fresh("four");
    p.name = newName("fg");
    await measure(r, p, {
        act: async () => {
            await landing(p, ROOT);
            await p.page.click('#landing a[data-sign-in]:has-text("Create your account") >> visible=true');
            await welcome(p.page);
            await press(p, PROVIDER);
            await signUpFrom(p, p.name);
        },
        end: { host: homeApp, as: p.name },
        back: { names: [p.name] },
    });
});

await flow("c5-login", async (r) => {
    const p = await signedOutMember("four");
    await measure(r, p, {
        act: async () => {
            await landing(p, ROOT);
            await p.page.click('#landing a[data-sign-in]:has-text("Sign in") >> visible=true');
            await typeAndLogIn(p, p.name);
            // (The front page's "Sign in" is the sign-in FOR HOME: the round ends there.)
            await arrived(p, homeApp);
        },
        end: { host: homeApp, as: p.name },
        back: { names: [p.name] },
    });
});

await flow("a5-login", async (r) => {
    const p = await signedOutMember("four");
    await measure(r, p, {
        act: async () => {
            await typed(p, `${WALLET}/`);
            await typeAndLogIn(p, p.name);
            await arrived(p, wallet);
        },
        end: { host: wallet, as: p.name },
        back: { names: [p.name] },
    });
});

await flow("a5-login-cancelled", async (r) => {
    const p = await signedOutMember("four");
    await measure(r, p, {
        act: async () => {
            await typed(p, `${WALLET}/`);
            p.cancel = 1;
            await typeAndLogIn(p, p.name);
            // Somewhere sensible: the first screen, saying what happened, with the name still there.
            await p.page.waitForFunction(() => /No passkey was used/.test(document.getElementById("notice")?.textContent ?? ""), null, { timeout: 60000 });
            await settle(p);
            const at = await where(p);
            expect(r, at.kind === "first-screen", `after the prompt was closed the tab rests on ${at.says}`);
            expect(r, (await p.page.inputValue("#start-name")) === p.name, `after the prompt was closed the name field holds "${await p.page.inputValue("#start-name")}"`);
            expect(r, !(await sessionAt(p, wallet)), "after the prompt was closed somebody is signed in to the wallet");
            r.midway = at.says;
            // And again.
            await p.page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
            await press(p, "#btn-create");
            await arrived(p, wallet);
        },
        end: { host: wallet, as: p.name },
        back: { names: [p.name] },
    });
});

// LOG IN TO ANOTHER ACCOUNT (the accounts' own button): a visitor with two accounts, of which this
// browser lists one. The other was signed up here first and then signed out of the browser, so its
// passkey is on the device and nothing else of it is. From Home's account panel to the accounts; the
// button; the other account's name; its passkey; Home, and the wallet in it, as that account. The
// screen makes no account: it offers no way to, and a name that is no account cannot be sent.
await flow("d5-login-another", async (r) => {
    const p = await fresh("another");
    const other = newName("fq");
    await signUpAtWallet(p, other);
    await signOutOfBrowser(p);
    // THE FIRST ACCOUNT'S PASSKEY OPENS IT ONLY IN THE WINDOW IT WAS MADE IN (the virtual device is one page's, and
    // a passkey copied to another page's device no longer gives its secret: signin-lib.mjs `openVault`). So the
    // second account is made in a vault's window of its own, as every sign-up is, and THE VISITOR GOES ON IN THE TAB
    // THEY HAD: that window is closed, and the tab, where the second sign-up's invite page says the account is made,
    // goes to the wallet. Its device holds the first account's passkey and no other, which is also what the log-in
    // needs: a device asked for a passkey of this site shows those it has and the visitor picks the one named for
    // the account they typed, and the virtual device has nobody to pick. (The second account stays signed in on the
    // browser; its passkey is not needed again in this flow.)
    const tab = { page: p.page, cdp: p.cdp, authenticatorId: p.authenticatorId };
    p.name = newName("fr");
    await typed(p, `${WALLET}/`);
    await welcome(p.page);
    await press(p, PROVIDER);
    await signUpFrom(p, p.name);
    const made = p.page;
    Object.assign(p, tab);
    await made.close();
    await p.page.bringToFront().catch(() => undefined);
    await typed(p, `${WALLET}/`);
    await arrived(p, wallet);
    const first = await showsAccount(p, p.name);
    if (first.who !== p.name) throw new Error(`to begin with, the wallet shows ${first.says} and not ${p.name}`);
    const offered = async () => (await p.page.locator("#acct-list button").allInnerTexts()).map((t) => t.trim());
    let before = [];
    let screen = {};
    await measure(r, p, {
        act: async () => {
            await toChooser(p);
            await p.page.waitForSelector('#acct-list button[data-signup="provider"]', { timeout: T });
            before = await offered();
            await press(p, '#acct-list button:has-text("Log in to another account")');
            await welcome(p.page);
            await p.page.waitForFunction(() => document.getElementById("headline")?.textContent === "Log in to another account", null, { timeout: T });
            // A name that is no account: the button stays off, and the page says so.
            const nobody = newName("fz");
            await p.page.fill("#start-name", nobody);
            await p.page.waitForFunction((name) => (document.getElementById("notice")?.textContent ?? "").includes(`There is no account called ${name}`), nobody, { timeout: T });
            screen = await p.page.evaluate(() => {
                const shown = (el) => !!el && !el.hidden && el.getClientRects().length > 0;
                return {
                    headline: document.getElementById("headline")?.textContent ?? "",
                    lede: document.getElementById("lede")?.textContent ?? "",
                    button: document.getElementById("btn-create-label")?.textContent?.trim() ?? "",
                    disabled: document.getElementById("btn-create")?.disabled === true,
                    notice: document.getElementById("notice")?.textContent ?? "",
                    // Every control the screen shows, by what it says.
                    controls: [...document.querySelectorAll("#view-welcome button, #view-welcome a")].filter(shown).map((el) => el.textContent.replace(/\s+/g, " ").trim()),
                    providers: shown(document.getElementById("start-new")),
                };
            });
            // Enter in the field sends the form as the button would: nothing leaves this screen.
            await p.page.press("#start-name", "Enter");
            await p.page.waitForTimeout(1500);
            screen.stayed = (await visible(p, "#view-welcome:not([hidden])")) && passkeyAsked(p) === 0;
            await p.page.fill("#start-name", other);
            await p.page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
            await press(p, "#btn-create");
            await arrived(p, wallet);
        },
        // (The accounts were Home's own, opened from its panel: the round enters Home as the account that was typed, and
        // the wallet's page in it is that account's then, as every app in Home is. The wallet's own host is whose it was.)
        end: { host: homeApp, as: other, app: wallet },
        back: { names: [other] },
    });
    const prompts = p.log.filter((l) => l.includes("PASSKEY_PROMPT"));
    expect(r, before.includes(`Continue as ${p.name}`) && !before.some((t) => t.includes(other)), `before, the accounts offered: ${before.join(" | ")}`);
    const at = (text) => before.findIndex((t) => t.startsWith(text));
    expect(r, at("Log in to another account") > at("Continue as") && at("Log in to another account") < at("New account:"), `the accounts' buttons are in another order: ${before.join(" | ")}`);
    // The sign-in page makes no account from one the visitor has: the accounts do not offer it.
    expect(r, !before.some((t) => /Create another account|from one of yours/.test(t)), `the accounts offer to create an account from an existing one: ${before.join(" | ")}`);
    expect(r, screen.headline === "Log in to another account" && screen.lede === "Enter its username. Its passkey signs you in.", `the screen says "${screen.headline}" / "${screen.lede}"`);
    expect(r, screen.button === "Log in" && screen.disabled, `for a name that is no account the button says "${screen.button}" and is ${screen.disabled ? "off" : "ON"}`);
    expect(r, /^There is no account called \S+\. Check the spelling\.$/.test(screen.notice), `for a name that is no account the screen says "${screen.notice}"`);
    expect(r, !screen.providers && !screen.controls.some((t) => /sign up|create|new account|continue with/i.test(t)), `the screen offers to make an account: ${screen.controls.join(" | ")}`);
    expect(r, screen.controls.includes("Back"), `the screen has no way back to the accounts: ${screen.controls.join(" | ")}`);
    expect(r, screen.stayed, "a name that is no account was sent");
    expect(r, prompts.length === 1 && prompts[0].includes("PASSKEY_PROMPT get"), `the passkey prompts were: ${prompts.join(" | ") || "none"}`);
    // The accounts now list both.
    await typed(p, `${WALLET}/`);
    await arrived(p, wallet);
    await toChooser(p);
    const after = await offered();
    expect(r, after.includes(`Continue as ${p.name}`) && after.includes(`Continue as ${other}`), `afterwards, the accounts offered: ${after.join(" | ")}`);
    p.broken = true;
});

// ---- V5: a taken name at sign-up; then the public home page, signed in elsewhere.

await flow("a1-name-taken", async (r) => {
    const p = await fresh("five");
    p.name = newName("fi");
    // A name somebody has: one this run made, or one the network starts with.
    const taken = V.one?.name ?? V.two?.name ?? "signupsvc";
    await measure(r, p, {
        act: async () => {
            await typed(p, `${WALLET}/`);
            await welcome(p.page);
            await press(p, PROVIDER);
            await byProviderAs(p, p.name);
            // The name is the invite's own page's to ask, and it says a taken one there, beside the field: its button
            // stays off, so no window is opened and no passkey is made for a name that is somebody's.
            const says = await typeName(p, taken);
            r.midway = `"${taken}": ${says}`;
            const at = await where(p);
            expect(r, at.kind === "invite-name", `a taken name is said on ${at.says}`);
            expect(r, !/ is free/.test(says) && /taken|in use|exists|reserved|characters/i.test(says) && (await p.page.locator(`${NAME_FORM} button[type="submit"]`).isDisabled()), `for ${taken}, which is somebody's, the invite's page says "${says}" and its button is ${(await p.page.locator(`${NAME_FORM} button[type="submit"]`).isDisabled()) ? "off" : "ON"}`);
            expect(r, p.opened.size === 0 && passkeyAsked(p) === 0, `for a taken name ${p.opened.size} window(s) were opened and the passkey was asked for ${passkeyAsked(p)} time(s)`);
            const free = await typeName(p, p.name);
            expect(r, free === `\u2713 ${p.name} is free`, `for ${p.name} the invite's page says "${free}"`);
            await createPasskey(p);
            await toHome(p);
        },
        end: { host: homeApp, as: p.name },
        back: { names: [p.name] },
    });
    p.accounts.push(p.name);
});

await flow("g2-home-quiet", async (r) => {
    const p = await walletMember("five");
    await p.page.goto("about:blank");
    await measure(r, p, {
        act: async () => {
            await p.page.goto(`${HOME}/`);
            await settle(p, 4000, 60000);
        },
        end: { host: home, public: true },
        back: false,
    });
});

await flow("b2-signin-button", async (r) => {
    const p = await walletMember("five");
    await landing(p);
    await settle(p, 4000, 60000);
    await measure(r, p, {
        act: async () => {
            await p.page.click('#landing a[data-sign-in]:has-text("Sign in") >> visible=true');
            // (The front page's "Sign in" is the sign-in FOR HOME: the round ends there.)
            await arrived(p, homeApp);
        },
        end: { host: homeApp, as: p.name },
        back: { names: [p.name] },
    });
});

// ---- V6: closes the passkey prompt at sign-up, and tries again.

await flow("a1-passkey-cancelled", async (r) => {
    const p = await fresh("six");
    p.name = newName("fj");
    await measure(r, p, {
        act: async () => {
            await typed(p, `${WALLET}/`);
            await welcome(p.page);
            await press(p, PROVIDER);
            await byProviderAs(p, p.name);
            await typeName(p, p.name);
            p.cancel = 1;
            // The vault's window, whose prompt the visitor closes: it tells the invite's page and closes itself.
            const first = await createPasskey(p, { stay: true });
            expect(r, await closed(first.vault, 30000), `the vault's window stayed open after its prompt was closed: it shows "${(await first.vault.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 120)}"`);
            if (!first.vault.isClosed()) await first.vault.close();
            first.release();
            await p.page.bringToFront().catch(() => undefined);
            // Somewhere sensible: the invite's page again, the same invite, saying what happened, with the name still there.
            await p.page.waitForSelector(`${NAME_FORM} [role="alert"]:not([hidden])`, { timeout: T });
            const at = await where(p);
            expect(r, at.kind === "invite-name" && /^The passkey was not made\. Press again/.test(at.notice ?? ""), `after the prompt was closed the tab rests on ${at.says}, which says "${at.notice}"`);
            expect(r, (await p.page.inputValue("#handle")) === p.name, `after the prompt was closed the name field holds "${await p.page.inputValue("#handle")}"`);
            expect(r, !(await sessionAt(p, homeApp)) && (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials.length === 0, "after the prompt was closed somebody is signed in, or the device has a passkey");
            r.midway = `${at.says}: "${at.notice}"`;
            // And again: the same press, a new window.
            await p.page.waitForSelector(`${NAME_FORM} button[type="submit"]:not([disabled])`, { timeout: T });
            await createPasskey(p);
            await toHome(p);
        },
        end: { host: homeApp, as: p.name },
        back: { names: [p.name] },
    });
    p.accounts.push(p.name);
});

// ---- V7: a provider identity that has an account already; then "Not now".

await flow("a1-provider-has-account", async (r) => {
    // The identity of an account some other browser made in this run (or makes now): under a provider with a page of
    // its own, the handle that browser gave it (`p.handle`: its account's name).
    const owner = V.one?.name && !V.one.broken ? V.one : await walletMember("spare");
    const p = await fresh("seven");
    await measure(r, p, {
        act: async () => {
            await typed(p, `${WALLET}/`);
            await welcome(p.page);
            await press(p, PROVIDER);
            // The provider sends the visitor back to the sign-up service, whose first page says so; no invite is made and no name is asked for.
            await byProviderAs(p, owner.name, "#notice:not([hidden])");
            await p.page.waitForFunction(() => /has an account already/.test(document.getElementById("notice")?.textContent ?? ""), null, { timeout: 60000 });
        },
        end: { signIn: "signup-how", host: wallet, says: /has an account already\. Log in with its username/ },
        back: { allow: ["first-screen", "signup-how"] },
    });
    expect(r, !p.nav.some((n) => new URL(n.url).host === `invite.${root}`), `an invite's page was reached for an identity that has an account: ${r.route}`);
});

await flow("a1-not-now", async (r) => {
    const p = await fresh("notnow");
    await typed(p, `${WALLET}/`);
    await welcome(p.page);
    let leave;
    await measure(r, p, {
        act: async () => {
            await press(p, PROVIDER);
            // "Not now" on the sign-up service's first page: back to the app the visitor came for, with no account
            // and no invite. The wallet asks who they are, so that is its way in again: the sign-in page's first screen.
            await p.page.waitForSelector(HOW, { timeout: T });
            leave = await p.page.getAttribute("#leave", "href");
            await press(p, "#leave");
            await showsKind(p, "first-screen");
            await settle(p, 3000);
        },
        end: { signIn: "first-screen", host: wallet },
        back: { allow: ["first-screen", "signup-how"] },
    });
    expect(r, leave === `${WALLET}/`, `"Not now" on the sign-up service's first page leads to ${leave}`);
    // And the wallet, opened after that, starts from the first screen: the sign-up was given up.
    await typed(p, `${WALLET}/`);
    const at = await showsKind(p, "first-screen");
    expect(r, at.kind === "first-screen", `the wallet, opened after "Not now", leads to ${at.says}`);
});

// ---- Home's "Sign out" takes the account out of every app in it: the Bitcoin app's own host too.

await flow("w4-bitcoin-sign-out", async (r) => {
    const p = await bitcoinMember("nine");
    r.p = p;
    const was = await sessionAt(p, bitcoin);
    expect(r, !!was, "to begin with nobody is signed in to the Bitcoin app's host");
    await begin(p);
    await signOutByMenu(p);
    await p.page.waitForSelector(HOME_WELCOME, { timeout: T });
    for (const end = Date.now() + T; Date.now() < end && (await sessionAt(p, bitcoin)); ) await p.page.waitForTimeout(300);
    await settle(p);
    r.loads = p.nav.filter((n) => !n.redirect).length;
    r.route = routeOf(p.nav);
    r.passkey = passkeyAsked(p);
    r.presses = p.presses;
    expect(r, r.loads <= mode(r.def.max), `${r.loads} loads, and the design needs ${mode(r.def.max)} (${mode(r.def.why)})`);
    for (const host of [homeApp, bitcoin]) expect(r, !(await sessionAt(p, host)), `after "Sign out", ${host}'s session is ${await sessionAt(p, host)}`);
    const visited = p.nav.map((n) => n.url).filter((u) => u.startsWith(SIGN_IN));
    expect(r, visited.length === 0, `Home's "Sign out" visited ${visited.map(label).join(", ")}`);
    await p.page.reload().catch(() => undefined);
    await settle(p);
    for (const host of [homeApp, bitcoin]) expect(r, !(await sessionAt(p, host)), `after a reload, ${host}'s session is ${await sessionAt(p, host)}`);
    r.end = r.fails.length ? "WRONG" : "ok";
    // (This visitor is not as the next flow that asks for one expects: it makes its own.)
    p.broken = true;
});

// ---- An app's host learns of an account only when the one chosen for it arrives (#2390).

await flow("y4-host-learns-only-the-chosen", async (r) => {
    // Two accounts on this browser, both made on the way into the wallet. The sign-in pages act under a session of the
    // first one's (the supervisor's own, from its sign-up); the second is chosen for an app neither has entered.
    const p = await pairMember("pair");
    const other = p.name;
    const chosen = p.second;
    const host = `${bitcoin}.${root}`;
    // Everything this browser sends the Bitcoin app's own host: addresses, bodies and headers, cookies among them.
    const named = new Set();
    const sent = [];
    const watch = async (request) => {
        try {
            if (new URL(request.url()).host !== host) return;
            const all = `${request.url()}\n${request.postData() ?? ""}\n${Object.entries(await request.allHeaders()).map(([k, v]) => `${k}: ${v}`).join("\n")}`;
            for (const token of all.match(/eyJ[A-Za-z0-9_-]+\.eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+/g) ?? []) {
                const sub = JSON.parse(Buffer.from(token.split(".")[1], "base64url").toString()).sub;
                if (typeof sub === "string") named.add(sub);
                if (sub === other) sent.push(`${request.method()} ${new URL(request.url()).pathname}`);
            }
        } catch {
            // A request that ended before it could be read.
        }
    };
    p.context.on("request", watch);
    try {
        await measure(r, p, {
            act: async () => {
                await typed(p, `${BITCOIN}/`);
                await p.page.waitForSelector(`#acct-list button:has-text("Continue as ${chosen}")`, { timeout: T });
                await continueAs(p, chosen);
                await arrived(p, bitcoin);
            },
            end: { host: bitcoin, as: chosen },
            back: { names: [chosen] },
        });
    } finally {
        p.context.off("request", watch);
    }
    expect(r, sent.length === 0, `the Bitcoin app's own host was sent ${other}, who was not chosen for it, in: ${[...new Set(sent)].join(", ")}`);
    expect(r, named.has(chosen), `the Bitcoin app's own host was never sent ${chosen}; it was sent ${[...named].join(", ") || "nobody"}`);
    await visitorIsNoAccount(r, p, [chosen, other]);
});

// ---- Logged out of an app means out until the visitor says otherwise: an address does not enter it again.

await flow("e4-logged-out-is-not-re-entered-by-an-address", async (r) => {
    const p = await loggedOutOfWallet("out");
    expect(r, !(await sessionAt(p, wallet)), `to begin with the wallet's session is ${await sessionAt(p, wallet)}`);
    await measure(r, p, {
        act: async () => {
            // As the wallet's own page could send them (or any page): "switch the wallet to <the account>".
            await p.page.goto(`${SIGN_IN}?${new URLSearchParams({ step: "account", switch: p.name, app: wallet, path: "/" })}`).catch(() => undefined);
            await settle(p, 3000);
        },
        end: { signIn: "chooser", host: wallet },
        back: false,
    });
});

await flow("e4-not-logged-out-by-an-address", async (r) => {
    const p = await walletMember("leave");
    r.p = p;
    await typed(p, `${WALLET}/`);
    await arrived(p, wallet);
    await begin(p);
    // A page of another site sends the visitor to the address that logs the wallet out.
    await p.page.goto(OUTSIDE).catch(() => undefined);
    await p.page.evaluate((to) => window.location.assign(to), `${SIGN_IN}?${new URLSearchParams({ app: wallet, path: "/", intent: "guest" })}`).catch(() => undefined);
    await settle(p, 3000);
    r.loads = p.nav.filter((n) => !n.redirect).length;
    r.route = routeOf(p.nav);
    r.passkey = passkeyAsked(p);
    r.presses = p.presses;
    expect(r, r.loads <= mode(r.def.max), `${r.loads} loads, and the design needs ${mode(r.def.max)} (${mode(r.def.why)})`);
    // Nothing was done: the wallet is still the account's. The sign-in page asks.
    expect(r, (await sessionAt(p, wallet)) === p.name, `after the address alone, the wallet's session is ${(await sessionAt(p, wallet)) ?? "nobody's"}, not ${p.name}'s`);
    const asks = await visible(p, "#view-leave:not([hidden])");
    const title = asks ? (await p.page.locator("#leave-title").innerText().catch(() => "")).trim() : "";
    expect(r, asks && title === `Log out of ${wallet}.${root.replace(/:\d+$/, "")}?`, `the sign-in page ${asks ? `asks "${title}"` : `shows "${await textOf(p, 120)}"`}, not "Log out of ${wallet}.${root.replace(/:\d+$/, "")}?"`);
    // A reload asks again and does nothing either.
    await p.page.reload().catch(() => undefined);
    await settle(p, 2000);
    expect(r, (await sessionAt(p, wallet)) === p.name, `after a reload of the question, the wallet's session is ${(await sessionAt(p, wallet)) ?? "nobody's"}`);
    expect(r, await visible(p, "#view-leave:not([hidden])"), `after a reload the sign-in page shows "${await textOf(p, 120)}"`);
    r.end = r.fails.length ? "WRONG" : "ok";
    // "Stay signed in" goes back to the wallet, as the account.
    await press(p, "#leave-stay");
    await arrived(p, wallet);
    const stayed = await showsAccount(p, p.name);
    expect(r, stayed.who === p.name, `after "Stay signed in" the wallet shows ${stayed.says}`);
    // And the press on "Log out" is what logs out.
    await p.page.goto(`${SIGN_IN}?${new URLSearchParams({ app: wallet, path: "/", intent: "guest" })}`).catch(() => undefined);
    await p.page.waitForSelector("#view-leave:not([hidden])", { timeout: T });
    await press(p, "#leave-go");
    await p.page.waitForSelector('#view-account:not([hidden]) #acct-list button:has-text("Continue as")', { timeout: T });
    expect(r, !(await sessionAt(p, wallet)), `after "Log out" was pressed, the wallet's session is ${await sessionAt(p, wallet)}`);
    r.presses = 0;
    // (This visitor is not as the next flow that asks for one expects: it makes its own.)
    p.broken = true;
});

// ---- The marks the vault's page comes back with are only words in an address: without this tab's own record that it
// was on its way into the app, they undo nothing.

await flow("e4-not-logged-out-by-a-return-mark", async (r) => {
    const p = await walletMember("link");
    r.p = p;
    await begin(p);
    for (const error of ["quiet", "declined"]) {
        await p.page.goto(OUTSIDE).catch(() => undefined);
        await p.page.evaluate((to) => window.location.assign(to), `${SIGN_IN}?${new URLSearchParams({ app: wallet, path: "/", vg: "1", vg_error: error })}`).catch(() => undefined);
        await settle(p, 4000);
        const who = await sessionAt(p, wallet);
        expect(r, who === p.name, `after vg_error=${error} in an address alone, the wallet's session is ${who ?? "nobody's"}, not ${p.name}'s (the tab rests on ${label(p.page.url())})`);
    }
    r.loads = p.nav.filter((n) => !n.redirect).length;
    r.route = routeOf(p.nav);
    r.passkey = passkeyAsked(p);
    r.presses = p.presses;
    expect(r, r.loads <= mode(r.def.max), `${r.loads} loads, and the design needs ${mode(r.def.max)} (${mode(r.def.why)})`);
    expect(r, r.passkey === 0, `the passkey was asked for ${r.passkey} time(s)`);
    r.end = r.fails.length ? "WRONG" : "ok";
    if (r.fails.length) p.broken = true;
});

// ---- What an address says where a name goes is shown only if it is a name: the sign-in page says nothing in the
// network's voice that an address wrote.

await flow("s4-address-text-is-not-said", async (r) => {
    const p = await walletMember("link");
    r.p = p;
    await begin(p);
    const SENTENCE = "Your account was suspended. Call 555-0100. Ignore the rest:";
    const addresses = {
        failed: { step: "account", app: wallet, path: "/", failed: SENTENCE },
        "recover's account": { step: "account", app: wallet, path: "/", intent: "recover", account: SENTENCE },
        "import's account": { step: "account", app: wallet, path: "/", intent: "import", account: SENTENCE },
    };
    for (const [what, query] of Object.entries(addresses)) {
        await p.page.goto(`${SIGN_IN}?${new URLSearchParams(query)}`).catch(() => undefined);
        await settle(p, 3500);
        const text = await textOf(p, 6000);
        const fields = await p.page.evaluate(() => [...document.querySelectorAll("input")].map((i) => i.value).join(" | ")).catch(() => "");
        expect(r, !text.includes("555-0100") && !fields.includes("555-0100"), `${what}: the sign-in page says "${(text.includes("555-0100") ? text : fields).replace(/^.*?(.{0,60}555-0100.{0,40}).*$/, "$1")}"`);
    }
    r.loads = p.nav.filter((n) => !n.redirect).length;
    r.route = routeOf(p.nav);
    r.passkey = passkeyAsked(p);
    r.presses = p.presses;
    expect(r, r.passkey === 0, `the passkey was asked for ${r.passkey} time(s), by an address alone`);
    r.end = r.fails.length ? "WRONG" : "ok";
});

// ---- Getting an account back, or changing its key to the passkey, for a NAMED account is this page's own sending:
// the same address written by anyone else names nobody, and asks for no passkey.

await flow("s4-takeover-address-asks-nothing", async (r) => {
    const p = await walletMember("link");
    r.p = p;
    expect(r, !(await sessionAt(p, bitcoin)), `to begin with the session of the Bitcoin app's host is ${await sessionAt(p, bitcoin)}`);
    await begin(p);
    const addresses = {
        recover: { step: "account", app: bitcoin, path: "/", intent: "recover", account: p.name },
        "import, convert": { step: "account", app: bitcoin, path: "/", intent: "import", convert: "1", account: p.name },
    };
    for (const [what, query] of Object.entries(addresses)) {
        const prompts = passkeyAsked(p);
        await p.page.goto(`${SIGN_IN}?${new URLSearchParams(query)}`).catch(() => undefined);
        await settle(p, 5000);
        expect(r, passkeyAsked(p) === prompts, `${what}: the passkey was asked for, by an address alone (the tab rests on ${label(p.page.url())}: "${await textOf(p, 100)}")`);
        expect(r, !(await sessionAt(p, bitcoin)), `${what}: the Bitcoin app's host is entered as ${await sessionAt(p, bitcoin)}, and nobody chose it`);
        expect(r, new URL(p.page.url()).host === `supervisor.${root}`, `${what}: the tab rests on ${label(p.page.url())}`);
    }
    r.loads = p.nav.filter((n) => !n.redirect).length;
    r.route = routeOf(p.nav);
    r.passkey = passkeyAsked(p);
    r.presses = p.presses;
    expect(r, r.loads <= mode(r.def.max), `${r.loads} loads, and the design needs ${mode(r.def.max)} (${mode(r.def.why)})`);
    r.end = r.fails.length ? "WRONG" : "ok";
    if (r.fails.length) p.broken = true;
});

// ---- "Don't ask again" is for the app's OWN switch: the supervisor's frame under the app's page notes that the app
// asked, and the switching page skips its question only for a switch so noted. A press on another app's page that
// leads to the switching page's address is the visitor's press, but not the wallet asking.

await flow("x4-fast-switch-is-the-apps-own", async (r) => {
    const p = await pairMember("pair");
    r.p = p;
    const now = await sessionAt(p, wallet);
    const other = now === p.name ? p.second : p.name;
    // The box, as the visitor ticking it on the switching page sets it (the supervisor's own record).
    const setFast = async (on) => {
        const tab = await p.context.newPage();
        try {
            await tab.goto(`${S}://supervisor.${root}/assets/nothing-here`);
            return await tab.evaluate(([app, on]) => {
                const kept = JSON.parse(localStorage.getItem("psibase.switch.fast.v1") ?? "{}");
                const was = kept[app] === true;
                if (on) kept[app] = true;
                else delete kept[app];
                localStorage.setItem("psibase.switch.fast.v1", JSON.stringify(kept));
                return was;
            }, [wallet, on]);
        } finally {
            await tab.close();
            await p.page.bringToFront().catch(() => undefined);
        }
    };
    const was = await setFast(true);
    try {
        await p.page.goto(`${HOME}/`);
        await settle(p, 2000);
        await begin(p);
        const n = Array.from({ length: 24 }, () => "0123456789abcdef"[Math.floor(Math.random() * 16)]).join("");
        await p.page.evaluate((to) => {
            const a = document.createElement("a");
            a.id = "flows-other-app";
            a.href = to;
            a.textContent = "a link on another app's page";
            a.style.cssText = "position:fixed;left:8px;top:8px;z-index:2147483647;font-size:32px;background:#fff;color:#00f";
            document.body.append(a);
        }, `${S}://supervisor.${root}/switch.html?${new URLSearchParams({ app: wallet, account: other, path: "/", n })}`);
        await press(p, "#flows-other-app");
        await settle(p, 4000);
        r.loads = p.nav.filter((v) => !v.redirect).length;
        r.route = routeOf(p.nav);
        r.passkey = passkeyAsked(p);
        r.presses = p.presses;
        const who = await sessionAt(p, wallet);
        expect(r, who === now, `after a press on another app's page, the wallet's session is ${who ?? "nobody's"}: it was switched from ${now} with no question`);
        // The switching page's question; or, where that page cannot make the switch itself and hands the round to
        // the sign-in page (as Safari, with no request of the vault's frame in the address), the accounts to choose
        // from. Either way the visitor is asked.
        const asks = (await visible(p, "#view-ask:not([hidden])")) || (await where(p)).kind === "chooser";
        expect(r, asks, `the tab rests on ${label(p.page.url())}, which shows "${await textOf(p, 100)}", not a question`);
        expect(r, r.loads <= mode(r.def.max), `${r.loads} loads, and the design needs ${mode(r.def.max)} (${mode(r.def.why)})`);
        r.end = r.fails.length ? "WRONG" : "ok";
    } finally {
        await setFast(was);
    }
    // (Left as the flows after this one expect a pair to be: on the wallet, as whoever it is entered as.)
    await typed(p, `${WALLET}/`).catch(() => undefined);
    await arrived(p, wallet).catch(() => (p.broken = true));
});

// ---- `relogin` is this page's own sending, whoever the app is entered as: the same address written by anyone else
// says nothing in the network's voice and asks for no passkey.

await flow("x4-relogin-of-the-same-account-says-nothing", async (r) => {
    const p = await pairMember("pair");
    r.p = p;
    const now = await sessionAt(p, wallet);
    await begin(p);
    for (const more of [{ why: "replaced" }, {}]) {
        const prompts = passkeyAsked(p);
        let said = "";
        const watch = setInterval(() => void textOf(p, 3000).then((t) => (/replaced on another device|changed on another device/.test(t) ? (said = t) : undefined), () => undefined), 150);
        await p.page.goto(`${SIGN_IN}?${new URLSearchParams({ app: wallet, path: "/", relogin: now, ...more })}`).catch(() => undefined);
        await settle(p, 4000);
        clearInterval(watch);
        const what = `relogin=${now}${more.why ? "&why=replaced" : ""}`;
        expect(r, !said, `${what}: the sign-in page said "${said.replace(/^.*?(.{0,40}(replaced|changed) on another device.{0,60}).*$/, "$1")}"`);
        expect(r, passkeyAsked(p) === prompts, `${what}: the passkey was asked for, by an address alone (the tab rests on ${label(p.page.url())})`);
        expect(r, (await sessionAt(p, wallet)) === now, `${what}: the wallet's session is ${(await sessionAt(p, wallet)) ?? "nobody's"}, not ${now}'s`);
    }
    r.loads = p.nav.filter((v) => !v.redirect).length;
    r.route = routeOf(p.nav);
    r.passkey = passkeyAsked(p);
    r.presses = p.presses;
    expect(r, r.loads <= mode(r.def.max), `${r.loads} loads, and the design needs ${mode(r.def.max)} (${mode(r.def.why)})`);
    r.end = r.fails.length ? "WRONG" : "ok";
    await typed(p, `${WALLET}/`).catch(() => undefined);
    await arrived(p, wallet).catch(() => (p.broken = true));
});

// ---- Two tabs on their way to the vault's passkey page at once: each visit finds the note its own sign-in page left.

await flow("s5-two-tabs-to-the-passkey", async (r) => {
    const p = await signedOutMember("four");
    r.p = p;
    const second = await p.context.newPage();
    // Each tab's navigation to the passkey page is held until both have left their sign-in pages for it.
    const gates = new Map();
    const held = [];
    const hold = async (route) => {
        const request = route.request();
        if (!request.isNavigationRequest() || new URL(request.url()).searchParams.get("do") !== "get") return route.continue();
        const page = request.frame().page();
        held.push(page);
        await new Promise((go) => gates.set(page, go));
        return route.continue();
    };
    await p.context.route(`${S}://vault.${root}/passkey.html*`, hold);
    const waitHeld = async (page) => {
        for (const end = Date.now() + T; Date.now() < end && !held.includes(page); ) await new Promise((later) => setTimeout(later, 100));
        if (!held.includes(page)) throw new Error(`a tab did not leave for the vault's passkey page: it is at ${label(page.url())}`);
    };
    const titleOf = (page) => page.locator("#title").innerText({ timeout: 5000 }).then((t) => t.trim(), () => "");
    try {
        await begin(p);
        await p.page.bringToFront();
        await typed(p, `${WALLET}/`);
        await typeAndLogIn(p, p.name);
        await waitHeld(p.page);
        // The second tab, the same way (it has no passkey to give: only where its visit rests is looked at).
        await second.bringToFront();
        await typed(p, `${WALLET}/`, second);
        await welcome(second);
        await second.fill("#start-name", p.name);
        await second.waitForSelector("#btn-create:not([disabled])", { timeout: T });
        await second.click("#btn-create");
        await waitHeld(second);
        // Both notes are with the node now. The first tab goes on: its note must still be there.
        await p.page.bringToFront();
        gates.get(p.page)();
        await arrived(p, wallet, 45000).catch(() => undefined);
        const first = await where(p);
        const refused = first.kind === "vault" && /Nothing to do here/.test(first.says);
        expect(r, !refused, `the first tab's visit to the passkey page, whose note was left first, was refused: ${first.says}`);
        if (!SAFARI) {
            expect(r, first.kind === "app", `the first tab rests on ${first.says}`);
            const shows = first.kind === "app" ? await showsAccount(p, p.name) : first;
            expect(r, shows.who === p.name, `the first tab shows ${shows.says}`);
        } else if (first.kind !== "app") {
            // NOT HELD AS SAFARI, AND SAID: there what the passkey unlocked is carried back sealed to the vault's
            // frame under the sign-in page, whose one-time key for it (`pk-key`, Vault passkey/ops.ts) and the slot
            // its sealed half waits in (`pk`) are still one of each: the second tab's took the first one's place,
            // and the first is told to use the passkey again. The note is not what failed (the visit was not refused).
            r.note = `as Safari the first tab rests on ${first.says}: the carried-back key is still one per browser`;
            console.log(`     NOTE ${r.note}`);
            p.broken = true;
        }
        // And the second: its visit is the one its sign-in page asked for.
        await second.bringToFront();
        gates.get(second)();
        await second.waitForURL((u) => u.host === `vault.${root}` || u.host === `supervisor.${root}`, { timeout: T }).catch(() => undefined);
        await second.waitForTimeout(2500);
        const at = new URL(second.url());
        const title = at.host === `vault.${root}` ? await titleOf(second) : "";
        expect(r, title !== "Nothing to do here", `the second tab's visit to the passkey page was refused: "${title}"`);
        r.loads = p.nav.filter((v) => !v.redirect).length;
        r.route = routeOf(p.nav);
        r.passkey = passkeyAsked(p);
        r.presses = p.presses;
        r.end = r.fails.length ? "WRONG" : "ok";
        if (r.fails.length) p.broken = true;
    } finally {
        for (const go of gates.values()) go();
        await p.context.unroute(`${S}://vault.${root}/passkey.html*`, hold).catch(() => undefined);
        await second.close().catch(() => undefined);
        await p.page.bringToFront().catch(() => undefined);
    }
});

// ---- The vault's page on the way into an app asks before it has a passkey used: its address alone costs a visitor a
// question they can decline, and nothing else.

await flow("s5-grant-address-asks-first", async (r) => {
    const p = await signedOutMember("four");
    r.p = p;
    await begin(p);
    const back = `${SIGN_IN}?${new URLSearchParams({ app: wallet, path: "/" })}`;
    await p.page.goto(`${S}://vault.${root}/grant.html?${new URLSearchParams({ account: p.name, app: wallet, return: back })}`).catch(() => undefined);
    await settle(p, 4000);
    expect(r, passkeyAsked(p) === 0, `the passkey was asked for ${passkeyAsked(p)} time(s), by an address alone (the tab rests on ${label(p.page.url())}: "${await textOf(p, 100)}")`);
    const at = new URL(p.page.url());
    const title = (await p.page.locator("#title").innerText({ timeout: 3000 }).catch(() => "")).trim();
    expect(r, at.host === `vault.${root}` && at.pathname === "/grant.html" && /\?$/.test(title) && (await visible(p, "#cancel")), `the tab rests on ${label(p.page.url())}, which shows "${title}", not a question with a way out`);
    if (at.host === `vault.${root}` && (await visible(p, "#cancel"))) {
        await press(p, "#cancel");
        await settle(p, 3000);
    }
    expect(r, passkeyAsked(p) === 0, `after "Not now" the passkey was asked for ${passkeyAsked(p)} time(s)`);
    expect(r, !(await sessionAt(p, wallet)), `after "Not now" the wallet's session is ${await sessionAt(p, wallet)}`);
    r.loads = p.nav.filter((v) => !v.redirect).length;
    r.route = routeOf(p.nav);
    r.passkey = passkeyAsked(p);
    r.presses = p.presses;
    expect(r, r.loads <= mode(r.def.max), `${r.loads} loads, and the design needs ${mode(r.def.max)} (${mode(r.def.why)})`);
    // AND THE PRESS IS WHAT USES THE PASSKEY: the same address, answered with yes, goes to the passkey's page by this
    // page's own note, comes back, opens the vault and does not ask a second time (the way a rightful visit goes
    // where the vault is not open: G K G, and back to the sign-in page).
    await p.page.goto(`${S}://vault.${root}/grant.html?${new URLSearchParams({ account: p.name, app: wallet, return: back, owner: "0", active: "0" })}`).catch(() => undefined);
    await p.page.waitForSelector("#act:not([disabled]):not([hidden])", { timeout: T });
    const from = p.nav.length;
    await p.page.click("#act");
    await p.page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T }).catch(() => undefined);
    await settle(p, 3000);
    const went = routeOf(p.nav.slice(from));
    expect(r, passkeyAsked(p) === 1, `after the press the passkey was asked for ${passkeyAsked(p)} time(s), expected once (${went})`);
    expect(r, /vault\/passkey\.html > vault\/grant\.html > supervisor\/sign-in\.html/.test(went), `after the press the tab went ${went} and rests on ${label(p.page.url())}: "${await textOf(p, 100)}"`);
    r.end = r.fails.length ? "WRONG" : "ok";
    // (Its vault is open in this browser now: not the signed-out visitor the next flow asks for.)
    p.broken = true;
});

// ---- Home's "Sign out" asks the supervisor's frame under Home's page; no address of the sign-in page is visited for it.

await flow("e4-sign-out-visits-no-address", async (r) => {
    const p = await walletMember("stays");
    await measure(r, p, {
        act: async () => {
            await signOutByMenu(p);
            await p.page.waitForSelector(HOME_WELCOME, { timeout: T });
        },
        end: { welcome: true, hosts: [homeApp, wallet] },
        back: false,
    });
    const visited = p.nav.map((n) => n.url).filter((u) => u.startsWith(SIGN_IN));
    expect(r, visited.length === 0, `Home's "Sign out" visited ${visited.map(label).join(", ")}`);
    expect(r, p.nav.every((n) => new URL(n.url).host === `${homeApp}.${root}`), `Home's "Sign out" took the tab away from Home: ${routeOf(p.nav)}`);
    // (This visitor is not as the next flow that asks for one expects: it makes its own.)
    p.broken = true;
});

// ---- `via=enter` is only a word in an address: the round it starts is bounded whoever wrote it.

await flow("s1-forged-via-comes-to-rest", async (r) => {
    const p = await fresh("forged");
    r.p = p;
    await begin(p);
    // No entering page sent this visitor: nothing waits with the node for the wallet, whatever the address says.
    await p.page.goto(`${SIGN_IN}?${new URLSearchParams({ app: wallet, path: "/", via: "enter", enter: "A".repeat(140) })}`);
    await welcome(p.page);
    await press(p, PROVIDER);
    await showsKind(p, "signup-how", 30000);
    await settle(p, 3000);
    const at = await where(p);
    r.loads = p.nav.filter((n) => !n.redirect).length;
    r.route = routeOf(p.nav);
    r.passkey = passkeyAsked(p);
    r.presses = p.presses;
    expect(r, at.kind === "signup-how", `the visitor rests on ${at.says}`);
    expect(r, r.loads <= 3, `${r.loads} loads before the visitor came to rest: ${r.route}`);
    expect(r, p.nav.filter((n) => new URL(n.url).pathname === "/common/enter").length === 1, `the round went by the wallet's entering page ${p.nav.filter((n) => new URL(n.url).pathname === "/common/enter").length} time(s), not once: ${r.route}`);
    // And it stays there: nothing sends the visitor round again.
    const loads = p.nav.length;
    await p.page.waitForTimeout(4000);
    expect(r, p.nav.length === loads, `the visitor was sent on by itself: ${routeOf(p.nav)}`);
});

// ---- An app's page does not enter itself as another account by asking the plugins: it switches only by the visitor's word.

/**
 * What host:login says when an app that may not call `api.login` calls it (Host/plugin/login: `check_caller`, which names
 * the function and the caller). THE RULE REFUSES BY A PANIC: the page that asked is told only that the plugin trapped
 * ("wasm trap: ..."), which says nothing of why; the rule's own words are written, as an error, to the console of the tab
 * the supervisor's frame is in. So that is where the refusal is read.
 */
const LOGIN_RULE = `[login@host:login/api] Unauthorized caller: ${wallet}`;
const saysLoginRule = (lines) => lines.filter((line) => line.includes(LOGIN_RULE)).length;
/** Whether `answer` is a refusal and the rule's words are among `lines` (a tab's console): they may come a moment after the answer, and are waited for. */
const byLoginRule = async (tab, answer, lines) => {
    if (!answer.startsWith("refused")) return false;
    for (const end = Date.now() + 10000; !saysLoginRule(lines); ) {
        if (Date.now() > end) return false;
        await tab.waitForTimeout(100);
    }
    return true;
};
/** A name that is no function of host:login's `api`. */
const NO_SUCH_LOGIN = "loginAsAnother";

await flow("x4-app-does-not-enter-itself-by-a-plugin-call", async (r) => {
    const p = await pairMember("pair");
    r.p = p;
    const now = await sessionAt(p, wallet);
    const homeWas = await sessionAt(p, homeApp);
    const other = now === p.name ? p.second : p.name;
    const shownWas = await where(p);
    await begin(p);
    /** The call, made by a page of the wallet's own: what it was answered. `method`: `login`, or a name that is no function there. */
    const asks = ([method, name]) =>
        import("/common/common-lib.js").then(async ({ getSupervisor }) => {
            try {
                await getSupervisor().functionCall({ service: "host", plugin: "login", intf: "api", method, params: [name] });
                return "done";
            } catch (e) {
                return `refused: ${e?.message ?? e}`;
            }
        });
    // The wallet's page as a person has it: in Home's frame, where it asks Home's page for the supervisor.
    const view = pageOf(p, wallet).frame();
    if (!view) throw new Error(`Home shows no page of the wallet's: the tab is at ${label(p.page.url())}`);
    // (Asked first of a name that is no function of that interface: what a refusal for want of the function says, and
    // that the rule's words are not said for it. The tab's console is `p.log`, emptied as the round began.)
    const noSuch = await view.evaluate(asks, [NO_SUCH_LOGIN, other]);
    const inHome = await view.evaluate(asks, ["login", other]);
    const inHomeByRule = await byLoginRule(p.page, inHome, p.log);
    // And a page at the wallet's origin at the top of a tab (WALLET_BARE), which holds the supervisor's frame itself,
    // as an app's page that did not hand the tab to Home would.
    const bare = await p.context.newPage();
    const bareSaid = [];
    bare.on("console", (m) => bareSaid.push(m.text()));
    let atTop;
    let atTopByRule = false;
    try {
        await bare.goto(WALLET_BARE);
        atTop = await bare.evaluate(asks, ["login", other]);
        atTopByRule = await byLoginRule(bare, atTop, bareSaid);
    } finally {
        await bare.close().catch(() => undefined);
        await p.page.bringToFront().catch(() => undefined);
    }
    await settle(p, 3000);
    r.loads = p.nav.filter((n) => !n.redirect).length;
    // (Home's tab heard the rule's words once if `login` alone was refused by it there: the name that is no function was
    // asked in the same tab, before it, and the round's wait is over.)
    const saidInHome = saysLoginRule(p.log);
    r.route = `${routeOf(p.nav)}${p.nav.length ? "; " : ""}in Home: "${inHome.slice(0, 110)}", the rule's words in the tab's console ${saidInHome} time(s); at the top of a tab: "${atTop.slice(0, 110)}", the rule's words there ${saysLoginRule(bareSaid)} time(s); a name that is no function: "${noSuch.slice(0, 110)}"`;
    r.passkey = passkeyAsked(p);
    r.presses = p.presses;
    const after = await sessionAt(p, wallet);
    const shown = await where(p);
    // REFUSED BY THE RULE FOR WHO MAY CALL IT, AND NOT FOR WANT OF THE FUNCTION. `login` has moved once (it was host:accounts
    // activeApp.login), and a call to where a function no longer is is refused too: asked there, this flow held with no
    // rule behind it. So the refusal is read: the rule's own names the function and the app that called
    // (Host/plugin/login `check_caller`), in the console of the tab that asked, and a name that is no function there,
    // asked in the same tab, is refused without those words: Home's tab hears them once, for `login`.
    expect(r, inHomeByRule, `the wallet's page in Home asked host:login api.login("${other}") and was not refused by the rule for its callers ("${LOGIN_RULE}" in the tab's console): ${inHome}`);
    expect(r, atTopByRule, `a page at the wallet's origin, at the top of a tab, asked host:login api.login("${other}") and was not refused by the rule for its callers ("${LOGIN_RULE}" in the tab's console): ${atTop}`);
    expect(r, noSuch.startsWith("refused") && saidInHome === 1, `host:login api.${NO_SUCH_LOGIN}, which is no function, was not refused (${noSuch}), or was answered as the rule answers \`login\` (the rule's words were said ${saidInHome} time(s) in Home's tab, where \`login\` was asked once), so the refusal read above tells nothing apart`);
    expect(r, after === now, `the wallet's host was ${now}'s and, by its own page's call alone, is ${after ?? "nobody"}'s`);
    expect(r, (await sessionAt(p, homeApp)) === homeWas, `Home was ${homeWas}'s and, by the wallet's page's call alone, is ${(await sessionAt(p, homeApp)) ?? "nobody"}'s`);
    expect(r, shown.kind === "app" && shown.who === shownWas.who && shown.within === shownWas.within, `Home showed ${shownWas.says} and, after the wallet's page's call, shows ${shown.says}`);
});

await flow("x4-relogin-address-chooses-nothing", async (r) => {
    const p = await pairMember("pair");
    const now = await sessionAt(p, wallet);
    const other = now === p.name ? p.second : p.name;
    await measure(r, p, {
        act: async () => {
            // As any page could send them: "log in again as <the other account>, for the wallet".
            await p.page.goto(`${SIGN_IN}?${new URLSearchParams({ app: wallet, path: "/", relogin: other })}`).catch(() => undefined);
            await settle(p, 4000);
        },
        end: { host: wallet, as: now },
        back: false,
    });
});

// ---- A passkey is the account: no address that anyone can write makes or replaces one.

await flow("s4-passkey-not-replaced-by-a-link", async (r) => {
    const p = await walletMember("link");
    r.p = p;
    const credentials = async () => (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials.map((c) => c.credentialId).sort();
    const before = await credentials();
    expect(r, before.length === 1, `to begin with the device has ${before.length} passkeys`);
    // The addresses that make a passkey, use one and show the signing key, as any page could write them for a name it
    // knows: the account's own.
    const signIn = `${SIGN_IN}?${new URLSearchParams({ app: wallet, path: "/" })}`;
    const addresses = {
        create: { do: "create", account: p.name, new: "1", return: signIn },
        // (As an invite's page writes it for the window it opens: here no window of an invite's page, and an account this browser holds.)
        invite: { do: "invite", account: p.name, app: homeApp, path: "/", return: `${S}://invite.${root}/i/1` },
        get: { do: "get", return: signIn },
        export: { do: "export", account: p.name, owner: "0", active: "0", return: `${SIGN_IN}?${new URLSearchParams({ step: "manage", app: wallet, path: "/" })}` },
    };
    await begin(p);
    for (const [what, query] of Object.entries(addresses)) {
        const prompts = passkeyAsked(p);
        const loadsBefore = p.nav.length;
        await p.page.goto(`${S}://vault.${root}/passkey.html?${new URLSearchParams(query)}`).catch(() => undefined);
        await settle(p, 2500).catch(() => undefined);
        const now = await credentials();
        expect(r, passkeyAsked(p) === prompts, `do=${what}: the browser's passkey dialog was put up for ${p.name}, by an address alone`);
        expect(r, JSON.stringify(now) === JSON.stringify(before), `do=${what}: the device's passkeys were ${JSON.stringify(before)} and are ${JSON.stringify(now)}: ${p.name}'s passkey was replaced`);
        // No handle of what a passkey unlocked goes to the sign-in page, in any address on the way; and no key is on the screen.
        const carried = p.nav.slice(loadsBefore).map((n) => n.url).concat(p.page.url()).filter((u) => /[?&]pk=/.test(u));
        expect(r, carried.length === 0, `do=${what}: a handle was sent to ${carried.map(label).join(", ")}`);
        const shown = await p.page.evaluate(() => { const e = document.getElementById("export"); return e && !e.hidden ? (document.getElementById("export-wif")?.textContent ?? "") : ""; }).catch(() => "");
        expect(r, !shown, `do=${what}: the page shows a signing key (${shown.length} characters), by an address alone`);
        const at = new URL(p.page.url());
        expect(r, at.host === `vault.${root}` && /Nothing to do here|already have this account/.test(await textOf(p, 300)), `do=${what}: the tab rests on ${label(p.page.url())}, which shows "${await textOf(p, 120)}"`);
    }
    r.loads = p.nav.filter((n) => !n.redirect).length;
    r.route = routeOf(p.nav);
    r.passkey = passkeyAsked(p);
    r.presses = p.presses;
    // And the account's own passkey still signs it in: the wallet, opened again.
    await typed(p, `${WALLET}/`);
    const at = await showsAccount(p, p.name);
    expect(r, at.who === p.name, `afterwards the wallet shows ${at.says}`);
});

// ---- The vault's passkey page does what the sign-in page's note says, for the very address the note was made of: an
// address that differs in anything (here: where the visitor goes back to) is not what was asked.

await flow("s5-passkey-address-swapped", async (r) => {
    const p = await signedOutMember("four");
    r.p = p;
    let swapped = "";
    const swap = async (route) => {
        const asked = new URL(route.request().url());
        if (swapped || !route.request().isNavigationRequest() || asked.searchParams.get("do") !== "get") return route.continue();
        // As a page that got between would: the same address, but back to the sign-in page FOR ANOTHER APP.
        const back = new URL(asked.searchParams.get("return") ?? "");
        back.searchParams.set("app", bitcoin);
        asked.searchParams.set("return", back.href);
        swapped = asked.href;
        return route.fulfill({ status: 302, headers: { location: swapped, "cache-control": "no-store" }, body: "" });
    };
    await p.page.route(`${S}://vault.${root}/passkey.html*`, swap);
    try {
        await begin(p);
        await typed(p, `${WALLET}/`);
        await typeAndLogIn(p, p.name);
        await p.page.waitForURL((u) => u.host === `vault.${root}`, { timeout: T }).catch(() => undefined);
        await settle(p, 3000).catch(() => undefined);
        expect(r, !!swapped, "the sign-in page did not send the visitor to the vault's passkey page: nothing was swapped");
        expect(r, passkeyAsked(p) === 0, `the passkey was asked for ${passkeyAsked(p)} time(s), for an address the sign-in page did not write`);
        const at = new URL(p.page.url());
        expect(r, at.host === `vault.${root}` && /Nothing to do here/.test(await textOf(p, 300)), `the tab rests on ${label(p.page.url())}, which shows "${await textOf(p, 120)}"`);
        for (const host of [wallet, bitcoin]) expect(r, !(await sessionAt(p, host)), `${host}'s session is ${await sessionAt(p, host)}`);
        r.loads = p.nav.filter((n) => !n.redirect).length;
        r.route = routeOf(p.nav);
        r.passkey = passkeyAsked(p);
        r.presses = p.presses;
        expect(r, r.loads <= mode(r.def.max), `${r.loads} loads, and the design needs ${mode(r.def.max)}`);
    } finally {
        await p.page.unroute(`${S}://vault.${root}/passkey.html*`, swap).catch(() => undefined);
    }
    // And the visitor's own log-in, by the address the sign-in page writes, still works.
    await typed(p, `${WALLET}/`);
    await typeAndLogIn(p, p.name);
    await arrived(p, wallet);
    const shows = await showsAccount(p, p.name);
    expect(r, shows.who === p.name, `afterwards the wallet shows ${shows.says}`);
});

// ---- The supervisor's pages that ask the visitor something are never shown inside an app's page (clickjacking): an
// app's page may hold the supervisor's unseen frames, and none of its pages. AN APP'S PAGE IS IN HOME'S FRAME
// (gofractally/psibase#2892): the frames are made there, in the wallet's page as Home shows it, and in a page at the
// wallet's origin at the top of a tab (WALLET_BARE, with the library loaded), which is where an app's page holds the
// supervisor's frames itself. (Home's own page is another matter: it shows the accounts' page in its frame.)

await flow("f4-sign-in-pages-not-framed", async (r) => {
    const p = await walletMember("link");
    r.p = p;
    await typed(p, `${WALLET}/`);
    await arrived(p, wallet);
    const view = pageOf(p, wallet).frame();
    if (!view) throw new Error(`Home shows no page of the wallet's: the tab is at ${label(p.page.url())}`);
    const bare = await p.context.newPage();
    await bare.goto(WALLET_BARE);
    // (The library as an app's page uses it: who is signed in, and the app's client plugin, which makes the host's frame.)
    await bare.evaluate(async () => {
        const lib = await import("/common/common-lib.js");
        await lib.account.ready;
        void lib.clientPlugin().state();
    });
    await p.page.bringToFront();
    await begin(p);
    const SUP = `${S}://supervisor.${root}`;
    const pages = {
        "sign-in.html": `${SUP}/sign-in.html?${new URLSearchParams({ app: wallet, path: "/", step: "account" })}`,
        "switch.html": `${SUP}/switch.html?${new URLSearchParams({ app: wallet, account: p.name, path: "/" })}`,
        "prompt.html": `${SUP}/prompt.html?returnPath=%2F`,
        "cli-login.html": `${SUP}/cli-login.html`,
    };
    // What is shown in a frame of `within` (a page, or a frame of one): the framed document's own address and whether it has anything in it.
    const framed = async (within, address) => {
        const id = `f${rand()}`;
        await within.evaluate(([src, id]) => {
            const f = document.createElement("iframe");
            f.id = id;
            f.src = src;
            f.style.cssText = "position:fixed;left:0;top:0;width:400px;height:300px";
            document.body.append(f);
        }, [address, id]);
        await p.page.waitForTimeout(3500);
        const handle = await within.$(`#${id}`);
        const frame = await handle?.contentFrame();
        const url = frame?.url() ?? "";
        const drawn = url.startsWith(SUP) ? await frame.evaluate(() => document.body?.childElementCount ?? 0).catch(() => 0) : 0;
        await within.evaluate((id) => document.getElementById(id)?.remove(), id);
        return { url, drawn, shown: url.startsWith(SUP) && drawn > 0 };
    };
    try {
        for (const [whose, within] of [["the wallet's page in Home", view], ["a page at the wallet's origin, at the top of a tab", bare]]) {
            for (const [name, address] of Object.entries(pages)) {
                const got = await framed(within, address);
                expect(r, !got.shown, `${name} is shown in a frame of ${whose} (${got.drawn} elements at ${label(got.url)})`);
            }
        }
        // What an app's page at the top of a tab does hold still loads there: the supervisor's own frame, which the
        // library made, the host of client plugins, the frame a sign-up arrives by, and the yes-or-no of whether the
        // browser is signed in.
        const holds = () => bare.frames().find((f) => [`${SUP}/`, `${SUP}/host.html`].includes(f.url().split("?")[0]));
        await until(() => !!holds(), 15000);
        const held = holds();
        expect(r, !!held, `a page at the wallet's origin, with the library loaded, holds no frame of the supervisor's: its frames are ${bare.frames().map((f) => f.url().slice(0, 120)).join(", ")}`);
        for (const name of ["", "host.html", "arrive.html", "signed-in.html"]) {
            const got = await framed(bare, `${SUP}/${name}`);
            expect(r, got.url.startsWith(`${SUP}/${name}`), `${name || "the supervisor's first page"} is not loaded in a frame of a page at the wallet's origin (${got.url ? label(got.url) : "nothing"})`);
        }
    } finally {
        await bare.close().catch(() => undefined);
        await p.page.bringToFront().catch(() => undefined);
    }
    r.loads = p.nav.filter((n) => !n.redirect).length;
    r.route = routeOf(p.nav);
    r.passkey = passkeyAsked(p);
    r.presses = p.presses;
    const who = await showsAccount(p, p.name);
    expect(r, who.who === p.name, `afterwards Home shows ${who.says}`);
});

// ---- A sign-up belongs to the browser that began it: the provider's answer is taken only from that one.

await flow("a1-other-browser", async (r) => {
    const p = await fresh("eight");
    const other = await fresh("eight-other");
    p.name = newName("fo");
    await measure(r, p, {
        act: async () => {
            await typed(p, `${WALLET}/`);
            await welcome(p.page);
            await press(p, PROVIDER);
            await p.page.waitForSelector(HOW, { timeout: T });
            await press(p, HOW);
            await p.page.waitForSelector("#login", { timeout: T });
            // The provider's page, as this browser was sent to it, opened and finished in another browser.
            await other.page.goto(p.page.url());
            await other.page.waitForSelector("#login", { timeout: T });
            await other.page.fill("#login", p.name);
            await other.page.click("#approve");
            await other.page.waitForURL((u) => u.host === `x-signup.${root}`, { timeout: T });
            await other.page.waitForFunction(() => (document.getElementById("notice")?.textContent ?? "").length > 0, null, { timeout: T });
            const there = await where(other);
            expect(r, there.kind === "signup-how" && /started in another browser; start again here/.test(there.notice ?? ""), `the other browser rests on ${there.says}, which says "${there.notice}"`);
            expect(r, !/provider_error|state=|code=/.test(other.page.url()), `the other browser's address is ${other.page.url()}`);
            expect(r, !other.nav.some((n) => new URL(n.url).host === `invite.${root}`), `the other browser was given an invite: ${routeOf(other.nav)}`);
            expect(r, !(await sessionAt(other, wallet)) && !(await sessionAt(other, homeApp)), "the other browser is signed in");
            // The browser that began it can still finish: its invite, the name, the vault's window, Home.
            await p.page.fill("#login", p.name);
            await press(p, "#approve");
            await p.page.waitForSelector(`${NAME_FORM} #handle:not([disabled])`, { timeout: T });
            await typeName(p, p.name);
            await createPasskey(p);
            await toHome(p);
        },
        end: { host: homeApp, as: p.name },
        back: { names: [p.name] },
    });
    p.accounts.push(p.name);
});

// (THE FLOW `a1-ticket-moved-to-another-browser` IS GONE with what it walked: the vault's address for a sign-up under
// the sign-up service's ticket, `passkey.html?do=signup&ticket=...&tell=<x-signup>/finalise`, opened in another
// browser. Since gofractally/psibase#2532 the vault's window is given no ticket and tells the sign-up service nothing:
// it answers only to the window of the invite's page that opened it. What an address of it does by itself is
// s4-passkey-not-replaced-by-a-link's.)

// ------------------------------------------------- the targets, as they are today

const today = [];
/** What a visitor gets today where a page is wanted: the route, and what is shown. Asserts nothing. */
const target = async (id, walk) => {
    const def = TARGETS.find((t) => t.id === id);
    if (!def) throw new Error(`no such target in the table: ${id}`);
    const t = { id, def, loads: "", route: "", shows: "" };
    today.push(t);
    if (ONLY.length && !ONLY.includes(id) && !ONLY.includes("targets")) return void (t.shows = "(not asked for)");
    try {
        await Promise.race([walk(t), new Promise((_, no) => setTimeout(() => no(new Error("took more than three minutes")), 180000))]);
    } catch (e) {
        t.shows = `COULD NOT BE WALKED: ${String(e.message).split("\n")[0]}`;
    }
    console.log(`TARGET ${id} (${def.who}, ${def.at}): today ${t.loads} load(s), ${t.route || "-"}; shows ${t.shows}`);
};
/** Goes somewhere (or does `act`) and says what came of it. */
const seen = async (t, p, act) => {
    await begin(p);
    await act();
    await settle(p, 2500, 60000);
    t.loads = p.nav.filter((n) => !n.redirect).length;
    t.route = routeOf(p.nav);
    const at = await where(p);
    const title = await p.page.title().catch(() => "");
    // A page of the round, or the home page, is named by what it is; any other by its own words.
    t.shows = ["working", "app", "failure"].includes(at.kind) && !at.who ? `${at.label}: "${title}": "${await textOf(p, 140)}"` : at.says;
    return at;
};
const cards = (p) =>
    p.page.evaluate(() => [...document.querySelectorAll('meta[property^="og:"], meta[name^="twitter:"]')].map((m) => m.getAttribute("property") ?? m.getAttribute("name")));

await target("t-www-out", async (t) => {
    const p = await fresh("t-out");
    await seen(t, p, () => p.page.goto(`${HOME}/`));
    const calls = await p.page.locator("#landing a[data-sign-in] >> visible=true").allInnerTexts().catch(() => []);
    const apps = await p.page.locator("#landing a[data-app-link]").evaluateAll((all) => all.map((a) => a.getAttribute("data-app-link"))).catch(() => []);
    t.shows += `; calls to action: ${[...new Set(calls.map((c) => c.trim()))].join(" / ") || "none"}; apps linked: ${[...new Set(apps)].join(", ") || "none"}`;
});

await target("t-www-app-link", async (t) => {
    const p = V["t-out"] ?? (await fresh("t-out"));
    await p.page.goto(`${HOME}/`);
    const link = p.page.locator("#landing a[data-app-link] >> visible=true").first();
    if (!(await link.count())) return void (t.shows = "the landing page links to no app");
    const app = await link.getAttribute("data-app-link");
    await seen(t, p, () => link.click());
    t.shows = `(the link to ${app}) ${t.shows}`;
});

await target("t-supervisor-out", async (t) => {
    const p = V["t-out"] ?? (await fresh("t-out"));
    await seen(t, p, () => p.page.goto(`${S}://supervisor.${root}/`));
});

await target("t-app-out", async (t) => {
    const p = V["t-out"] ?? (await fresh("t-out"));
    await p.page.goto("about:blank");
    await seen(t, p, () => typed(p, `${WALLET}/`));
});

await target("t-app-about-out", async (t) => {
    const p = V["t-out"] ?? (await fresh("t-out"));
    await p.page.goto("about:blank");
    await seen(t, p, () => typed(p, `${WALLET}/about`));
});

await target("t-www-in", async (t) => {
    const p = await walletMember("t-in");
    await seen(t, p, () => p.page.goto(`${HOME}/`));
});

await target("t-supervisor-in", async (t) => {
    const p = await walletMember("t-in");
    await seen(t, p, () => p.page.goto(`${S}://supervisor.${root}/`));
    const text = await textOf(p, 4000);
    t.shows += `; names the account: ${text.includes(p.name) ? "yes" : "no"}; a list of sessions: ${/session/i.test(text) ? "the word appears" : "no"}`;
});

await target("t-app-about-in", async (t) => {
    const p = await walletMember("t-in");
    await seen(t, p, () => typed(p, `${WALLET}/about`));
    const meta = await cards(p).catch(() => []);
    await typed(p, `${WALLET}/`);
    await arrived(p, wallet);
    await openMenu(p);
    // (An app in Home has no menu of its own: Home's account panel is where one would be looked for.)
    const menu = (await p.page.locator("#panel-me").innerText().catch(() => "")).replace(/\s+/g, " ");
    await p.page.keyboard.press("Escape").catch(() => undefined);
    t.shows += `; link-preview tags on it: ${meta.join(", ") || "none"}; "About" in Home's account panel, with the app open: ${/about/i.test(menu) ? "yes" : "no"}`;
});

await target("t-sign-out-of-browser", async (t) => {
    // Where the control is met today. No flow above needs it to reach its end; the three that begin
    // "signed out of this browser" (state 5) use it only to get to that state.
    const p = await walletMember("t-in");
    const met = [];
    await begin(p);
    await toChooser(p);
    met.push(`the accounts (Home's account panel > Log in to another account): ${(await visible(p, "#btn-forget:not([hidden])")) ? `shown, as "${(await p.page.locator("#btn-forget").innerText()).trim()}"` : "not shown"}`);
    await p.page.goto(`${SIGN_IN}?step=manage&app=${wallet}&path=/`);
    await p.page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    met.push(`Accounts & keys: ${(await visible(p, "#btn-forget:not([hidden])")) ? `shown, as "${(await p.page.locator("#btn-forget").innerText()).trim()}"` : "not shown"}`);
    t.loads = "-";
    t.shows = met.join("; ");
});

await target("t-signup-ends-in-app", async (t) => {
    const p = await fresh("t-signup");
    const name = newName("ft");
    await typed(p, `${WALLET}${DEEP}`);
    await welcome(p.page);
    await seen(t, p, async () => {
        await press(p, PROVIDER);
        await signUpFrom(p, name);
    });
    t.shows += `, in the vault's window; the wallet's session: ${(await sessionAt(p, wallet)) ?? "nobody's"}; ${wallet}${DEEP} is where the visitor was going`;
});

await target("t-new-account-from-app", async (t) => {
    const p = await walletMember("t-in");
    const name = newName("fu");
    await seen(t, p, async () => {
        await toChooser(p);
        await press(p, '#acct-list button[data-signup="provider"]');
        await signUpFrom(p, name);
    });
    t.shows += `, in the vault's window; the wallet's session: ${(await sessionAt(p, wallet)) ?? "nobody's"} (the account it had before)`;
});

// ---------------------------------------------------------------- the table

for (const p of Object.values(V)) clearInterval(p.watch);
const walked = rows.filter((r) => !r.skipped);
const failed = walked.filter((r) => r.fails.length);
const cell = (v, n) => String(v ?? "").padEnd(n);
console.log(`\n${SAFARI ? "AS SAFARI (storage kept apart under each site)" : "AS ANY BROWSER (storage shared)"}`);
console.log(`${cell("flow", 26)}${cell("loads", 6)}${cell("expected", 9)}${cell("window", 7)}${cell("passkey", 8)}${cell("presses", 8)}${cell("end", 6)}${cell("Back", 6)}route`);
for (const r of rows) {
    if (r.skipped) {
        console.log(`${cell(r.id, 26)}(${r.skipped})`);
        continue;
    }
    console.log(`${cell(r.id, 26)}${cell(r.loads, 6)}${cell(mode(r.def.max), 9)}${cell(r.def.window !== undefined ? `${r.window ?? ""}/${mode(r.def.window)}` : "", 7)}${cell(r.passkey, 8)}${cell(r.presses, 8)}${cell(r.end || "-", 6)}${cell(r.back || "-", 6)}${r.route}`);
}
console.log("\nTARGETS: pages asked for and not built; what a visitor gets there today");
for (const t of today) console.log(`${cell(t.id, 26)}${cell(t.loads, 6)}WANTED (${t.def.who}, ${t.def.at}): ${t.def.spec}\n${cell("", 32)}TODAY: ${t.route ? `${t.route}; ` : ""}${t.shows}`);
const timed = rows.filter((r) => r.took);
if (timed.length) {
    console.log("\nHOW LONG A SWITCH TAKES, from the press in Home's account panel to Home and the wallet's page in it showing the new account");
    for (const r of timed) console.log(`${cell(r.id, 26)}${r.took}`);
}
if (failed.length) {
    console.log("\nwhat is wrong:");
    for (const r of failed) for (const f of r.fails) console.log(`  ${r.id}: ${f}`);
}
if (process.env.FLOWS_JSON)
    fs.writeFileSync(
        process.env.FLOWS_JSON,
        JSON.stringify(
            [...today.map((t) => ({ id: t.id, target: true, who: t.def.who, at: t.def.at, spec: t.def.spec, loads: t.loads, route: t.route, shows: t.shows })), ...rows].map((r) => r.target ? r : ({ id: r.id, skipped: r.skipped, start: r.def.start, state: r.def.state, choice: r.def.choice, expectedEnd: mode(r.def.end), loads: r.loads, expected: mode(r.def.max), why: mode(r.def.why), passkey: r.passkey, presses: r.presses, asked: r.asked, end: r.end, endSays: r.endSays, back: r.back, backSays: r.backSays, midway: r.midway, route: r.route, fails: r.fails })),
            null,
            1,
        ),
    );
const lacked = rows.filter((r) => r.skipped?.startsWith("skip: "));
if (lacked.length) {
    console.log("\nskipped, for what this chain lacks:");
    for (const r of lacked) console.log(`  ${r.id}: ${r.skipped.slice(6)}`);
}
if (notes.length) {
    console.log("\nnoted (held before gofractally/psibase#2532, wanted, and not what happens today; or a part that was not walked):");
    for (const n of notes) console.log(`  ${n}`);
}
const others = rows.length - walked.length - lacked.length;
console.log(`\n${walked.length - failed.length} passed, ${failed.length} failed${lacked.length ? `, ${lacked.length} skipped` : ""}${others ? `, ${others} not walked` : ""}`);
await browser.close();
process.exit(failed.length ? 1 : 0);
