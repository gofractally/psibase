// THE MOCK OF THE APP'S FIRST PAGE (welcome-mock.html; `yarn mock:welcome` writes mock-dist/welcome-mock.html, one
// file that opens from disk). The page itself is app.ts (which view the address asks for, and who it is drawn for)
// with its views: welcome.ts, the making form making.ts and separate.ts. Here it has the dummy hooks (hooks-dummy.ts:
// sample data in memory, no node, no plugin). NOTHING LIVE IS WIRED HERE: the real page is this same app.ts on the
// live hooks (live.ts, new.html).
//
// WHAT IS THE MOCK'S OWN, and not the page's: the strip above it (it says it is sample data, and shows each state),
// the stand-ins below, the notes at the foot, how long its network takes, and WHAT A NAME COSTS (a stand-in for the
// rule, name-price-stand-in.ts, handed to the page through its hooks as the rule will be). THE IMAGE BESIDE THE NAME,
// AND EVERY ACCOUNT'S FACE, is the page's and the library's (the image every page draws for an account); the mock
// only hands over the robots' parts, which it carries in its one file.
//
// THE STATES (`?show=<state>` in the address):
//   none      no account here yet, invited to none: the welcome is the page (this, where none is asked for)
//   own       two accounts that only the person runs (one of each kind underneath: nothing drawn says which)
//   mixed     those two among three the person runs with others, with an invitation, proposals to approve and one
//             to send
//   making    the two, and one that is being made: here the network never answers, so it stays so (and so does any
//             made here)
//   refused   the two, and one the network refused (its name is somebody else's)
//   unread    the list could not be read: "Not available", Refresh (the press reads it: the same as `mixed`)
//   loading   the list has not answered yet (here it never does)
// EXCEPT IN `making`, AN ACCOUNT MADE HERE TAKES 2.5 SECONDS, and is then made, or refused as a network would
// refuse it (a name that is taken, somebody added who is no account).
//
// WHERE THE PAGE'S LINKS LEAD (the fragment of the address). The first six are THE PAGE'S OWN, here as on a network
// (app.ts); the last two are the mock's, for what is another page there:
//   (none)                 the page
//   #how                   "How it works": a few cases, each a card (the page's own second view: welcome.ts `guide`)
//   #details               the long text, one link away from the cases ("All the details": welcome.ts `details`)
//   #new                   the making form (making.ts). `&name=<typed>` in the address: the form opens with that
//                          typed into the name, as a person would type it (so that a name the person can pay, and
//                          one they cannot, each have an address; a short one too: `?show=own&name=bobby#new`)
//                          `&has=<psi>` in the address: what the person has, where it is not the sample's 1,000
//                          psi (so that a name that fits, and costs more than they have, has an address too)
//   #new/<name>            the making form, filled in with the refused one of that name (Edit)
//   #separate              "A separate account" (separate.ts): the second way, from the link under the making form
//   #invite                a stand-in for the page of the app that makes invitations, where that view's one action
//                          leads: it is not part of this mock
//   #/<account>/<tab>      a stand-in for the account's own page (the site's first page with an account in its
//                          address): it is not part of this mock
//
// `&as=today` IN THE ADDRESS, in any state and at any view: THE PAGE AS A NETWORK CAN ANSWER IT TODAY. Names have no
// price and nothing says what the person has (no price line and no "?"; the shortest name is the rule's 8); a long
// name is refused before anything is asked of the network (which names: a stand-in here, on a network the page's own
// program says it of each name); "A separate account" has no fee line; and the image's guide has only the examples
// that need nothing of a network. It is what the real page draws, with the sample data: for pictures of it, and for
// the walk. The states' links keep it.
import { tokenCoin } from "../../../../../user/CommonApi/common/packages/common-lib/src/coin";
// (THE ROBOTS' PARTS, IN THE PAGE ITSELF: a mock is one file and fetches nothing, so it takes the parts' file as it is
// and never the module that fetches it. A live page asks for them where a node serves them.)
import { ROBOT_PARTS } from "../../../../../user/CommonApi/common/packages/common-lib/src/robot-parts";

import { AT, type AppHooks, mountApp, viewOf } from "./app";
import type { Draft, Group, Invite, Live, Token } from "./hooks";
import { SAMPLE_RULE, type SampleGroup, makeDummy } from "./hooks-dummy";
import { CALLED, figure, makingsOf } from "./making";
import { standInQuote } from "./name-price-stand-in";
import { el } from "./page";

const SHOW = { none: "None yet", own: "Two of your own", mixed: "Your own and shared", making: "One being made", refused: "One refused", unread: "Could not be read", loading: "Still loading" } as const;
type Show = keyof typeof SHOW;
const ME = "alice1";
const PEOPLE = [ME, "bob2", "carol3", "dave4", "erin5"];
/** How long the mock's network takes to answer for an account that is being made. */
const TAKES = 2500;

const address = new URLSearchParams(window.location.search);
const asked = address.get("show") as Show | null;
const show: Show = asked && asked in SHOW ? asked : "none";
/** `&as=today`: the page as a network can answer it today. */
const today = address.get("as") === "today";
/** A stand-in, for `&as=today`, for which names would be refused before anything is asked of the network. */
const notYet = (name: string) => (name.length > 12 ? `An account cannot be named ${name} yet. Try a shorter or simpler name.` : null);

// THE TOKEN A NAME IS PAID IN, as the page is handed it: its name and its coin (the generated coin of a token that
// has no picture of its own, as every page draws it). And what the person has of it.
const PSI: Token = { name: "psi", coin: `data:image/svg+xml,${encodeURIComponent(tokenCoin("psi", "psi").svg)}` };
const PAID = { token: PSI, precision: 4 };
const given = address.has("has") ? Number(address.get("has")) : NaN;
const HAS = { units: Math.round((Number.isFinite(given) && given >= 0 ? given : 1000) * 10 ** PAID.precision), precision: PAID.precision, token: PSI };

// (In the order a network hands them over, which is by the account's number: not the alphabet's.)
// TWO THAT ONLY THE PERSON RUNS, one of each kind underneath. The page draws nothing of the kind.
const SAVINGS: SampleGroup = { account: "savings2", kind: "one-owner", people: [ME], needed: 1, approvers: 1 };
const SHOP: SampleGroup = { account: "shop4", kind: "shared", people: [ME], needed: 1, approvers: 1 };
const OWN = [SAVINGS, SHOP];
const MIXED: SampleGroup[] = [
    SAVINGS,
    // Two that wait for the person's approval.
    { account: "team7", kind: "shared", people: [ME, "bob2", "carol3"], needed: 2, approvers: 3, waiting: [{ id: 7, proposer: "bob2", reason: "Pay the hosting bill", approvals: 1, needed: 2 }, { id: 9, proposer: "carol3", reason: "", approvals: 1, needed: 2 }] },
    SHOP,
    // One that has its approvals and is the person's to send.
    { account: "garden2", kind: "shared", people: [ME, "dave4"], needed: 2, approvers: 2, waiting: [{ id: 12, proposer: "dave4", reason: "", approvals: 2, needed: 2, approved: ["dave4", ME] }] },
    // One the person proposed: it waits for the others, and is not counted.
    { account: "book-club9", kind: "shared", people: [ME, "bob2", "carol3", "dave4", "erin5"], needed: 3, approvers: 5, waiting: [{ id: 15, proposer: ME, reason: "", approvals: 1, needed: 3 }] },
    // One the person is invited to.
    { account: "bakery5", kind: "shared", people: ["bob2", "dave4"], invited: [ME], needed: 2, approvers: 2, wanted: 2 },
];
/** What the person is making as `making` opens, and what was refused as `refused` opens (the name is somebody else's). */
const BEING_MADE: Draft = { name: "trip-fund8", people: [ME], needed: 1 };
const REFUSED: Draft = { name: "cafe-club6", people: [ME], needed: 1 };

const dummy = makeDummy({
    user: ME,
    accounts: [...PEOPLE, ...MIXED.map((group) => group.account), REFUSED.name],
    groups: show === "none" ? [] : show === "mixed" || show === "unread" || show === "loading" ? MIXED : OWN,
    // (THE RULE OF A NAME AS IT IS WITH A MARKET FOR NAMES: no shortest length. A short name is bought at its price.
    // The longest is the real one, the client plugin's `name_rule()`. As a network answers today: the rule as it is.)
    rule: today ? SAMPLE_RULE : { ...SAMPLE_RULE, min: 1 },
    ...(today ? { refusal: notYet } : { quote: (name: string) => standInQuote(name, PAID), funds: HAS }),
    // (THE SECOND WAY: where it leads here, and an example of what the network takes there; today nothing says that.)
    separate: today ? { href: "#invite" } : { href: "#invite", fee: { units: 1 * 10 ** PAID.precision, precision: PAID.precision, token: PSI } },
});
const { watchShared, invites, making } = dummy;
if (!watchShared || !invites || !making) throw new Error("the dummy lists no accounts, or makes none");

// WHAT THE PAGE WATCHES, per state. `unread`: the first time the page opens its watches they cannot be read, and
// when it opens them anew (Refresh) they can. `loading`: nothing answers.
type Watch<T> = (onItem: (item: Live<T>) => void) => () => void;
/** How many times the page opened its watches since it was drawn. */
let opened = 0;
const answered =
    <T>(read: Watch<T>): Watch<T> =>
    (onItem) => {
        if (show === "loading") return () => {};
        if (show !== "unread" || opened > 1) return read(onItem);
        onItem({ pending: false, followed: false, error: "The network did not answer." });
        return () => {};
    };
const shared = answered<Group[]>(watchShared);

// HOW THE MOCK'S NETWORK ANSWERS FOR AN ACCOUNT THAT IS BEING MADE: after `TAKES`, as the dummy answers (made, or
// refused in the network's words). In `making`, never. What a state opens with is answered at once.
let opening = true;
const create = (draft: Draft): Promise<void> => {
    if (show === "making") return new Promise(() => {});
    if (opening) return making.create(draft);
    return new Promise((done, refused) => window.setTimeout(() => making.create(draft).then(done, refused), TAKES));
};
/** What the page is handed: the dummy's, with the state's answers and the mock's network in front of them. */
const hooks: AppHooks = {
    session: dummy.session,
    onSession: dummy.onSession,
    signIn: dummy.signIn,
    making: { ...making, create },
    watchShared: (onItem) => {
        opened++;
        return shared(onItem);
    },
    invites: { ...invites, watch: answered<Invite[]>(invites.watch) },
};
const makings = makingsOf(create);
if (show === "making") makings.start(BEING_MADE);
if (show === "refused") makings.start(REFUSED);
opening = false;

/**
 * What the images are drawn with: the robots' parts, which the mock carries in its one file. And THE MOCK SHOWS THE
 * GUIDE OF AN IMAGE WHOLE (`paid`), as it will be where a picture of one's own is sold; its notes say that none is
 * yet. A page on a network says only what is so there, and so does the mock as a network answers today.
 */
const DRAWN = { robots: ROBOT_PARTS, paid: !today };

// ---------------------------------------------------------------- the mock's own

const bar = document.createElement("nav");
bar.className = "mock-bar";
bar.setAttribute("aria-label", "Mock states");
bar.append(`Mock with sample data${today ? ", as a network can answer today" : ""}. You are ${ME}${today ? "" : ` and have ${figure(HAS)} ${PSI.name}`}. Accounts there are: ${PEOPLE.join(", ")}.`);
for (const [name, words] of Object.entries(SHOW)) {
    const to = document.createElement("a");
    to.textContent = words;
    to.href = `?show=${name}${today ? "&as=today" : ""}`;
    to.setAttribute("aria-current", String(name === show));
    bar.append(to);
}
document.body.prepend(bar);

// THE NOTES AT THE FOOT: what the mock shows that is not so yet, and what it leaves open. Drawn by the mock only.
// (As a network answers today the mock draws no price, no fee and no example that is sold nowhere: its notes say what
// is left out, and why.)
/** How the real page comes by the robots' drawings, which the mock has in its one file. */
const ROBOTS_ARRIVE = "The real page loads the robots' drawings when it first draws one: until they are there, and if they cannot be loaded, only the ring round each is drawn.";
const NOTES = today
    ? [
          "Open question: the app is still called “Shared accounts”, though its first page is now for every account you have.",
          "No price is drawn: names are not sold on any network yet (issue 2784, draft PR 2785). A name of 8 letters or more is free and a shorter one cannot be made at all; that limit goes away when names are sold.",
          "Which names are refused here is an example (longer than 12 letters). On a network the real rule answers for each name; which long names can be made is an open question.",
          "Not on the main branch yet: acting for an account that is yours alone with no second step (draft PR 2626; PR 3056 does the same for a shared account that one of its owners can act for alone).",
          "Not built yet: adding a second owner to an account that is yours alone, and going back to one. In the sample data savings2 and shop4 are built differently inside, and the page shows no difference.",
          "“A separate account” leads to Invite's own page, which makes the invitation and then the account. No fee is drawn: Invite does not tell another page its fee today, and is not yet told that the account is for you.",
          `The picture beside the name is the one every page will draw for that account, worked out from the name alone. ${ROBOTS_ARRIVE} Choosing the picture opens its guide, with the credit for the robots' drawings. A picture of your own and an image with no rim are not sold on any network yet (issue 3075), so the guide does not speak of them here.`,
      ]
    : [
          "Open question: the app is still called “Shared accounts”, though its first page is now for every account you have.",
          "The prices are examples, not the final rule (issue 2784, draft PR 2785): the proposed opening prices by a name's length, plus up to 100% more for a name made of common letters. Nobody pays them today: names are not sold on any network yet. Today a name of 8 letters or more is free and a shorter one cannot be made at all; that limit goes away when names are sold.",
          "Not on the main branch yet: acting for an account that is yours alone with no second step (draft PR 2626; PR 3056 does the same for a shared account that one of its owners can act for alone).",
          "Not built yet: adding a second owner to an account that is yours alone, and going back to one. In the sample data savings2 and shop4 are built differently inside, and the page shows no difference.",
          "“A separate account” leads to Invite's own page, which makes the invitation and then the account. Its fee here is an example; Invite does not tell another page its fee today, and is not yet told that the account is for you.",
          `The picture beside the name is the one every page will draw for that account, worked out from the name alone. ${ROBOTS_ARRIVE} Choosing the picture opens its guide, with the credit for the robots' drawings; the guide speaks of a picture of your own and of an image with no rim, and neither is sold on any network yet (issue 3075).`,
      ];
document.body.append(el("aside", { class: "mock-notes", id: "mock-notes" }, el("h2", {}, "Notes (mock only)"), el("ol", {}, ...NOTES.map((note) => el("li", {}, note)))));

const page = document.getElementById("page")!;

// WHAT IS ANOTHER PAGE ON A NETWORK, and a note of the mock's here: where "A separate account" leads on, and an
// account's own page.
const ACCOUNT_PAGE = /^#\/([a-z0-9-]+)\/(people|waiting)$/;
const standIn = (words: string) => el("div", { class: "mock-note", id: "mock-note" }, words, el("a", { id: "back", href: AT.list }, "‹ Your accounts"));
const elsewhere = (at: string): HTMLElement | null => {
    if (at === "#invite") return standIn("Mock: here Invite's own page opens (“New account”), told that the account is for you. It is not part of this mock.");
    const account = ACCOUNT_PAGE.exec(at);
    return account ? standIn(`Mock: here the page of @${account[1]} opens${account[2] === "waiting" ? ", at what waits" : ""}, as it is today. It is not part of this mock.`) : null;
};
/** The view of the page's own that the address asks for; none: a note of the mock's stands there. */
const viewNow = () => (window.location.hash === "#invite" || ACCOUNT_PAGE.test(window.location.hash) ? undefined : viewOf(window.location.hash, !!making.separate));

// (`unread`: each time the list is opened its watches cannot be read, until Refresh. Told before the page is.)
window.addEventListener("hashchange", () => {
    if (viewNow()?.at === "list") opened = 0;
});

// THE PAGE ITSELF, as on a network: app.ts, with the mock's hooks, what the state opens with as being made, and the
// mock's notes where a link leads to another page.
mountApp(page, hooks, DRAWN, { account: (name, tab) => `#/${name}/${tab}`, makings, other: elsewhere });

// (`name` in the address: typed into the form as a person would type it, the first time the form opens. Told after
// the page is, which has drawn the form by then.)
let typed = address.get("name");
const typeName = () => {
    const view = viewNow();
    if (view?.at !== "form") return;
    const name = page.querySelector<HTMLInputElement>(`#${CALLED.id}`);
    if (typed && name && !view.edit) {
        name.value = typed;
        name.dispatchEvent(new Event("input", { bubbles: true }));
    }
    typed = null;
};
window.addEventListener("hashchange", typeName);
typeName();
