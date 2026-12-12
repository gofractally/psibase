// Profiles' page: a view of the profiles service's client plugin. See
// index.html. Every read and every command is a call of the plugin; what is
// shown changes when the plugin says it changed (its events come from
// blocks), never from a command's own return.
import { type ClientPluginState, account, clientPlugin } from "@psibase/common-lib";

type Page = { first: number | null; after: string | null; last: number | null; before: string | null };
type Connection<T> = { edges: { node: T }[]; pageInfo: { hasNextPage: boolean }; block: number };
type Profile = { account: string; display_name: string; bio: string; avatar: string };
type Asking = { id: string; app: string; origin: string; what: string; account: string; asked_at: number };
type Granted = { app: string; what: string; since: number };

type Methods = {
    my_profile: { args: Record<string, never>; result: Profile };
    set_profile: { args: { display_name: string; bio: string }; result: string };
    permissions: { args: { page: Page }; result: Connection<Granted> };
    revoke: { args: { app: string }; result: null };
    requests: { args: { page: Page }; result: Connection<Asking> };
    pending_request: { args: { id: string }; result: Asking | null };
    answer_request: { args: { id: string; allow: boolean }; result: null };
    grant: { args: { app: string }; result: null };
    declined: { args: { page: Page }; result: Connection<Granted> };
    ask_again: { args: { app: string }; result: null };
};
type Events = {
    permission_changed: { app: string };
    requests_changed: Record<string, never>;
    profile_changed: Record<string, never>;
};

const plugin = clientPlugin<Methods, Events>();
const PAGE: Page = { first: 100, after: null, last: null, before: null };

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const el = <K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, className?: string) => {
    const made = document.createElement(tag);
    if (text !== undefined) made.textContent = text;
    if (className) made.className = className;
    return made;
};
const when = (seconds: number) => (seconds ? new Date(seconds * 1000).toLocaleDateString() : "");
const why = (e: unknown) => (e as Error)?.message ?? String(e);

// ------------------------------------------------------------ the state

// The way back to the network's front page: the account module's address.
($("home-link") as HTMLAnchorElement).href = account.links.home();

let state: ClientPluginState = plugin.state();
const drawState = () => {
    $("who").textContent =
        state.status === "starting" ? "Connecting" : state.user ? `@${state.user}` : "Not signed in";
    const banner = $("banner");
    const behind = state.status === "stale" || state.status === "not live";
    banner.hidden = !behind;
    if (behind)
        banner.textContent =
            state.status === "stale"
                ? `What is shown may be behind: ${state.reason || "the connection is being made again"}.`
                : `What is shown is not being kept current: ${state.reason}.`;
    const signedIn = !!state.user && state.status !== "starting";
    for (const id of ["display-name", "bio"]) ($(id) as HTMLInputElement).disabled = !signedIn;
    drawSave();
};

// ---------------------------------------------------------- my profile

let saved: Profile | undefined;
let saving = false;
const name = $<HTMLInputElement>("display-name");
const bio = $<HTMLTextAreaElement>("bio");
const dirty = () => !!saved && (name.value !== saved.display_name || bio.value !== saved.bio);
const drawSave = () => {
    $<HTMLButtonElement>("save").disabled = !state.user || saving || !dirty();
};
const readProfile = async () => {
    if (!state.user) return;
    const before = saved;
    saved = await plugin.call("my_profile", {});
    // What the user is typing is theirs: only fields they have not changed are replaced.
    if (!before || name.value === before.display_name) name.value = saved.display_name;
    if (!before || bio.value === before.bio) bio.value = saved.bio;
    drawSave();
};
name.addEventListener("input", drawSave);
bio.addEventListener("input", drawSave);
$("profile-form").addEventListener("submit", (event) => {
    event.preventDefault();
    if (saving || !dirty()) return;
    saving = true;
    drawSave();
    const status = $("save-status");
    status.className = "note";
    status.textContent = "Sent, waiting for a block";
    plugin
        .call("set_profile", { display_name: name.value, bio: bio.value })
        // Resolved: the transaction was applied in a block.
        .then(readProfile)
        .then(
            () => (status.textContent = "Saved"),
            (e) => {
                status.className = "note bad";
                status.textContent = `Not saved: ${why(e)}`;
            },
        )
        .finally(() => {
            saving = false;
            drawSave();
        });
});

// ------------------------------------------------- requests and grants

const act = (button: HTMLButtonElement, run: () => Promise<unknown>, note: HTMLElement) => {
    button.disabled = true;
    run().catch((e) => {
        button.disabled = false;
        note.className = "note bad";
        note.textContent = why(e);
    });
};
/** An account name as the page shows one: the `@` mark and the one style, whole. Only for names the program writes. */
const accountName = (name: string) => {
    const made = el("span", `@${name}`, "account-name");
    made.dataset.account = name;
    return made;
};
/** What an app asks, in words, with its name as a name. */
const asks = (r: Asking) => {
    const text = el("div");
    text.append(
        accountName(r.app),
        " asks to read profiles: the display name, the few words and the picture that every account shows." +
            (r.origin && r.origin !== r.app ? " It asked while you were in " : ""),
        ...(r.origin && r.origin !== r.app ? [accountName(r.origin), "."] : []),
    );
    return text;
};

// EACH REQUEST IS ANSWERED WHERE IT IS LISTED, IN ONE PRESS (the owner, 2026-12-10: no "Decide" and then
// "Allow"). The plugin says `requests_changed` when it is decided, and the row is gone; the section with it when
// nothing waits.
const readRequests = async () => {
    const box = $("requests");
    const section = $("waiting");
    if (!state.user) return void (section.hidden = true);
    const page = await plugin.call("requests", { page: PAGE });
    section.hidden = !page.edges.length;
    box.replaceChildren(
        ...page.edges.map(({ node }) => {
            const row = el("div", undefined, "row");
            const text = el("div");
            const note = el("small", `asked ${when(node.asked_at)}. Either answer is kept, and you can change it below.`);
            text.append(asks(node), note);
            const answers = el("div", undefined, "answers");
            const allow = el("button", "Allow", "primary");
            const decline = el("button", "Don't allow");
            allow.dataset.testid = "request-allow";
            decline.dataset.testid = "request-decline";
            const answer = (yes: boolean) => {
                allow.disabled = decline.disabled = true;
                plugin.call("answer_request", { id: node.id, allow: yes }).catch((e) => {
                    allow.disabled = decline.disabled = false;
                    note.className = "note bad";
                    note.textContent = why(e);
                });
            };
            allow.addEventListener("click", () => answer(true));
            decline.addEventListener("click", () => answer(false));
            answers.append(allow, decline);
            row.append(text, answers);
            return row;
        }),
        ...(page.pageInfo.hasNextPage ? [el("p", "100 and more.", "note")] : []),
    );
};

const readGranted = async () => {
    const box = $("granted");
    if (!state.user) return box.replaceChildren(el("p", "Sign in to see them.", "empty"));
    const page = await plugin.call("permissions", { page: PAGE });
    if (!page.edges.length) return box.replaceChildren(el("p", "No app reads profiles for you.", "empty"));
    box.replaceChildren(
        ...page.edges.map(({ node }) => {
            const row = el("div", undefined, "row");
            const text = el("div");
            const note = el("small", `since ${when(node.since)}`);
            const name = el("div");
            name.append(accountName(node.app));
            text.append(name, note);
            const revoke = el("button", "Stop");
            revoke.addEventListener("click", () => act(revoke, () => plugin.call("revoke", { app: node.app }), note));
            row.append(text, revoke);
            return row;
        }),
        ...(page.pageInfo.hasNextPage ? [el("p", "100 and more.", "note")] : []),
    );
};

/** The apps the user said no to: a no is kept as a yes is, and is changed here. */
const readDeclined = async () => {
    const box = $("declined");
    const section = $("refused");
    if (!state.user) return void (section.hidden = true);
    const page = await plugin.call("declined", { page: PAGE });
    section.hidden = !page.edges.length;
    box.replaceChildren(
        ...page.edges.map(({ node }) => {
            const row = el("div", undefined, "row");
            const text = el("div");
            const note = el("small", `since ${when(node.since)}`);
            const name = el("div");
            name.append(accountName(node.app));
            text.append(name, note);
            const answers = el("div", undefined, "answers");
            const allow = el("button", "Allow");
            const again = el("button", "Ask me again");
            allow.addEventListener("click", () => act(allow, () => plugin.call("grant", { app: node.app }), note));
            again.addEventListener("click", () => act(again, () => plugin.call("ask_again", { app: node.app }), note));
            answers.append(allow, again);
            row.append(text, answers);
            return row;
        }),
    );
};

// --------------------------------------------------------------- wiring

const quietly = (run: () => Promise<unknown>) => void run().catch((e) => console.error("profiles:", why(e)));
const readAll = () => {
    quietly(readProfile);
    quietly(readRequests);
    quietly(readGranted);
    quietly(readDeclined);
};

// Subscribe first, then read.
plugin.on("profile_changed", () => quietly(readProfile));
plugin.on("requests_changed", () => quietly(readRequests));
plugin.on("permission_changed", () => {
    quietly(readGranted);
    quietly(readDeclined);
});
// Another app's plugin needs a decision only this page can explain: it is in the list, with its two answers.
plugin.onPresent(() => void readRequests().then(() => $("waiting").scrollIntoView({ block: "start" }), () => undefined));
// Another account, or the plugin was started again: everything read is void.
plugin.onSession(() => {
    saved = undefined;
    readAll();
});
let started = false;
plugin.onState((next) => {
    state = next;
    drawState();
    if (!started && next.status !== "starting") {
        started = true;
        readAll();
    }
});
