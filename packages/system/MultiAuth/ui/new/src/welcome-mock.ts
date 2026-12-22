// THE MOCK OF THE APP'S FIRST PAGE (welcome-mock.html; `yarn mock:welcome` writes mock-dist/welcome-mock.html, one
// file that opens from disk). The page itself is welcome.ts, with the dummy hooks (hooks-dummy.ts: sample data in
// memory, no node, no plugin). NOTHING LIVE IS WIRED: no build but the mock's has this page yet.
//
// WHAT IS THE MOCK'S OWN, and not the page's: the strip above it (it says it is sample data, and shows each state),
// the stand-ins below, and the notes for the owner at the foot.
//
// THE STATES (`?show=<state>` in the address, as the "New shared account" page's mock has them: hooks-mock.ts):
//   none      in no shared account, invited to none: the welcome is the page (this, where none is asked for)
//   some      in three, nothing waiting for the person
//   waiting   in three, with an invitation, proposals to approve and one to send
//   unread    the list could not be read: "Not available", Refresh (the press reads it: the same as `waiting`)
//   loading   the list has not answered yet (here it never does)
//
// WHERE THE PAGE'S LINKS LEAD HERE (the fragment of the address):
//   (none)                 the page
//   #how                   the write-up, "How shared accounts work" (the page's own second view: welcome.ts `guide`)
//   #new                   THE MAKING FORM AS IT IS TODAY (page.ts, the page served as /new.html), on the same
//                          sample data: an account made there is in the list when the person comes back
//   #/<account>/<tab>      a stand-in for the account's own page (the site's first page with an account in its
//                          address, People and Waiting): it is not part of this mock
import { type Group, type Invite, type Live, type SharedHooks } from "./hooks";
import { type SampleGroup, makeDummy } from "./hooks-dummy";
import { el, mount as mountForm } from "./page";
import { type Mounted, type Ways, type WelcomeHooks, guide, mount as mountWelcome } from "./welcome";

const SHOW = { none: "In none yet", some: "In some, nothing waiting", waiting: "In some, with things waiting", unread: "Could not be read", loading: "Still loading" } as const;
type Show = keyof typeof SHOW;
const ME = "alice1";
const PEOPLE = [ME, "bob2", "carol3", "dave4", "erin5"];

const asked = new URLSearchParams(window.location.search).get("show") as Show | null;
const show: Show = asked && asked in SHOW ? asked : "none";

// (In the order a network hands them over, which is by the account's number: not the alphabet's.)
const TEAM: SampleGroup = { account: "team7", people: [ME, "bob2", "carol3"], needed: 2, approvers: 3 };
const GARDEN: SampleGroup = { account: "garden2", people: [ME, "dave4"], needed: 2, approvers: 2 };
const CLUB: SampleGroup = { account: "book-club9", people: [ME, "bob2", "carol3", "dave4", "erin5"], needed: 3, approvers: 5 };
const QUIET = [TEAM, GARDEN, CLUB];
const BUSY: SampleGroup[] = [
    // Two that wait for the person's approval.
    { ...TEAM, waiting: [{ id: 7, proposer: "bob2", reason: "Pay the hosting bill", approvals: 1, needed: 2 }, { id: 9, proposer: "carol3", reason: "", approvals: 1, needed: 2 }] },
    // One that has its approvals and is the person's to send.
    { ...GARDEN, waiting: [{ id: 12, proposer: "dave4", reason: "", approvals: 2, needed: 2, approved: ["dave4", ME] }] },
    // One the person proposed: it waits for the others, and is not counted.
    { ...CLUB, waiting: [{ id: 15, proposer: ME, reason: "", approvals: 1, needed: 3 }] },
    // One the person is invited to.
    { account: "bakery5", people: ["bob2", "dave4"], invited: [ME], needed: 2, approvers: 2, wanted: 2 },
];

const dummy = makeDummy({
    user: ME,
    accounts: [...PEOPLE, ...BUSY.map((group) => group.account)],
    groups: show === "none" ? [] : show === "some" ? QUIET : BUSY,
});
const { watchShared, invites } = dummy;
if (!watchShared || !invites) throw new Error("the dummy lists no shared accounts");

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
const hooks: WelcomeHooks = {
    watchShared: (onItem) => {
        opened++;
        return shared(onItem);
    },
    invites: { ...invites, watch: answered<Invite[]>(invites.watch) },
};
const WAYS: Ways = { making: "#new", guide: "#how", account: (name, tab) => `#/${name}/${tab}` };
/** The making form's hooks: the form alone. (The lists are this page's now; and the dummy's "switch" would make the mock somebody else.) */
const formHooks: SharedHooks = { session: dummy.session, onSession: dummy.onSession, signIn: dummy.signIn, making: dummy.making };

// ---------------------------------------------------------------- the mock's own

const bar = document.createElement("nav");
bar.className = "mock-bar";
bar.setAttribute("aria-label", "Mock states");
bar.append(`Mock with sample data. You are ${ME}. Accounts there are: ${PEOPLE.join(", ")}.`);
for (const [name, words] of Object.entries(SHOW)) {
    const to = document.createElement("a");
    to.textContent = words;
    to.href = `?show=${name}`;
    to.setAttribute("aria-current", String(name === show));
    bar.append(to);
}
document.body.prepend(bar);

// NOTES FOR THE OWNER: two questions this page raises and does not answer. Drawn by the mock only.
document.body.append(
    el(
        "aside",
        { class: "mock-notes", id: "mock-notes" },
        el("h2", {}, "Notes for the owner (mock only)"),
        el(
            "ol",
            {},
            el("li", {}, "After “Create shared account”, is this the page a person lands on? Issue 3026 asks where Create ends."),
            el("li", {}, "If owned accounts stay a separate way, where are they seen and managed? This page does not answer that."),
        ),
    ),
);

const page = document.getElementById("page")!;
const TAB = { people: "People", waiting: "Waiting" } as const;
const standIn = (words: string) => el("div", { class: "mock-note", id: "mock-note" }, words, el("a", { id: "back", href: "#" }, "‹ Shared accounts"));
let shown: Mounted | undefined;
const route = () => {
    shown?.stop();
    shown = undefined;
    delete page.dataset.at;
    delete page.dataset.welcome;
    const at = window.location.hash;
    const account = /^#\/([a-z0-9-]+)\/(people|waiting)$/.exec(at);
    window.scrollTo(0, 0);
    if (at === "#how") {
        document.body.dataset.view = "guide";
        page.replaceChildren(guide({ back: "#", making: WAYS.making }));
    } else if (at === "#new") {
        document.body.dataset.view = "form";
        const form = el("div", { id: "form" });
        page.replaceChildren(standIn("Mock: the making form as it is today."), form);
        shown = mountForm(form, formHooks);
    } else if (account) {
        document.body.dataset.view = "account";
        page.replaceChildren(standIn(`Mock: here the page of @${account[1]} opens at ${TAB[account[2] as keyof typeof TAB]}, as it is today. It is not part of this mock.`));
    } else {
        document.body.dataset.view = "welcome";
        opened = 0;
        shown = mountWelcome(page, hooks, WAYS);
    }
};
window.addEventListener("hashchange", route);
route();
