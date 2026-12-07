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
const asks = (r: Asking) =>
    `${r.app} asks to read profiles: the display name, the few words and the picture of any account` +
    (r.origin && r.origin !== r.app ? `, while you were in ${r.origin}` : "") +
    ".";

const readRequests = async () => {
    const box = $("requests");
    if (!state.user) return box.replaceChildren(el("p", "Sign in to see them.", "empty"));
    const page = await plugin.call("requests", { page: PAGE });
    if (!page.edges.length) return box.replaceChildren(el("p", "Nothing is waiting.", "empty"));
    box.replaceChildren(
        ...page.edges.map(({ node }) => {
            const row = el("div", undefined, "row");
            const text = el("div");
            text.append(el("div", asks(node)), el("small", `asked ${when(node.asked_at)}`));
            const open = el("button", "Decide");
            open.addEventListener("click", () => (window.location.hash = `#/request/${encodeURIComponent(node.id)}`));
            row.append(text, open);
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
            text.append(el("div", node.app), note);
            const revoke = el("button", "Stop");
            revoke.addEventListener("click", () => act(revoke, () => plugin.call("revoke", { app: node.app }), note));
            row.append(text, revoke);
            return row;
        }),
        ...(page.pageInfo.hasNextPage ? [el("p", "100 and more.", "note")] : []),
    );
};

// ------------------------------------------ one request: #/request/<id>

const requestId = () => {
    const match = /^#\/request\/(.+)$/.exec(window.location.hash);
    return match ? decodeURIComponent(match[1]) : undefined;
};
const drawRequest = async () => {
    const section = $("request");
    const id = requestId();
    if (!id || !state.user) return void (section.hidden = true);
    const asked = await plugin.call("pending_request", { id });
    section.hidden = false;
    const status = $("request-status");
    status.textContent = "";
    const buttons = [$<HTMLButtonElement>("request-allow"), $<HTMLButtonElement>("request-decline")];
    if (!asked) {
        $("request-text").textContent = "This request is no longer waiting: it was decided, or it was made on another device.";
        $("request-note").textContent = "";
        buttons.forEach((b) => (b.hidden = true));
        return;
    }
    $("request-text").textContent = asks(asked);
    $("request-note").textContent =
        "Allowed, it is not asked again, and you can stop it below at any time. Not allowed, nothing is kept and it may ask again another day.";
    buttons.forEach((b, i) => {
        b.hidden = false;
        b.disabled = false;
        b.onclick = () =>
            act(
                b,
                async () => {
                    await plugin.call("answer_request", { id, allow: i === 0 });
                    window.location.hash = "";
                },
                status,
            );
    });
};
window.addEventListener("hashchange", () => void drawRequest().catch(() => undefined));

// --------------------------------------------------------------- wiring

const quietly = (run: () => Promise<unknown>) => void run().catch((e) => console.error("profiles:", why(e)));
const readAll = () => {
    quietly(readProfile);
    quietly(readRequests);
    quietly(readGranted);
    quietly(drawRequest);
};

// Subscribe first, then read.
plugin.on("profile_changed", () => quietly(readProfile));
plugin.on("requests_changed", () => {
    quietly(readRequests);
    quietly(drawRequest);
});
plugin.on("permission_changed", () => quietly(readGranted));
// Another app's plugin needs a decision only this page can explain.
plugin.onPresent(({ request }) => (window.location.hash = `#/request/${encodeURIComponent(request)}`));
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
