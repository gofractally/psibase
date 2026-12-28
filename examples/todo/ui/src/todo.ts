// THE PAGE'S SCRIPT: a view of the app's client plugin.
//
// What it is. The code behind ../../site/index.html. It does three things:
// asks the plugin for the list and draws it; tells the plugin what the
// person did (add, done, remove); and shows who is signed in.
//
// What it does NOT do, and cannot: build a transaction, send a query, hold
// a session or a key. It has no `fetch`. Everything goes through
// `clientPlugin()`, which reaches this app's own client plugin
// (../../client-plugin) and no other. So nothing a page's script could be
// tricked into doing reaches further than what the plugin offers.
//
// Nothing here names the app's account. The page library takes it from the
// address the page was loaded from.

import { account, clientPlugin } from "/common/common-lib.js";

// ---------------------------------------------------------------------------
// The plugin's interface, as this page uses it. It mirrors
// ../../client-plugin/api/src/lib.rs: the same names, as JSON.
// ---------------------------------------------------------------------------

type Item = { id: number; text: string; done: boolean };

/** Which page of a list: `first` rows after the cursor `after`. An unused part is null, never left out. */
type Page = { first: number | null; after: string | null; last: number | null; before: string | null };

/** A page of a list: the rows, and whether there are more. */
type Connection<T> = {
    edges: { node: T; cursor: string }[];
    pageInfo: { hasNextPage: boolean; endCursor: string };
};

type Methods = {
    items: { args: { page: Page }; result: Connection<Item> };
    // Each command resolves, once its transaction is in a block, with a
    // sentence saying what was done.
    add: { args: { text: string }; result: string };
    done: { args: { id: number }; result: string };
    remove: { args: { id: number }; result: string };
};

type Events = {
    /** The list changed: read it again. */
    changed: Record<string, never>;
};

const plugin = clientPlugin<Methods, Events>();

/** How many items are asked for at a time. */
const ROWS = 50;

// ---------------------------------------------------------------------------
// The parts of the page
// ---------------------------------------------------------------------------

const part = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const who = part<HTMLParagraphElement>("who");
const form = part<HTMLFormElement>("add");
const input = part<HTMLInputElement>("text");
const welcome = part<HTMLParagraphElement>("welcome");
const list = part<HTMLUListElement>("items");
const more = part<HTMLParagraphElement>("more");
const status = part<HTMLParagraphElement>("status");

/** What happened, or what went wrong, in the plugin's own words. */
const say = (text: string, failed = false) => {
    status.textContent = text;
    status.classList.toggle("failed", failed);
};

/**
 * An account's name, shown the one way names are shown: with the @ mark,
 * whole, in one style. Every name on the page goes through here.
 */
const accountName = (name: string): HTMLElement => {
    const span = document.createElement("span");
    span.className = "account";
    span.textContent = `@${name}`;
    return span;
};

// ---------------------------------------------------------------------------
// Drawing the list
// ---------------------------------------------------------------------------

/** How many items are shown. "Show more" asks for one more page's worth. */
let wanted = ROWS;

const row = (item: Item): HTMLLIElement => {
    const li = document.createElement("li");
    li.classList.toggle("done", item.done);

    const label = document.createElement("label");
    const box = document.createElement("input");
    box.type = "checkbox";
    box.checked = item.done;
    // Done is done: the service has no action to undo it. Remove the item
    // and add it again instead.
    box.disabled = item.done;
    box.addEventListener("change", () => act(() => plugin.call("done", { id: item.id })));
    const text = document.createElement("span");
    // `textContent`, never innerHTML: an item's text is whatever somebody
    // typed, and must be shown as text.
    text.textContent = item.text;
    label.append(box, text);

    const remove = document.createElement("button");
    remove.type = "button";
    remove.className = "quiet";
    remove.textContent = "Remove";
    remove.setAttribute("aria-label", `Remove "${item.text}"`);
    remove.addEventListener("click", () => act(() => plugin.call("remove", { id: item.id })));

    li.append(label, remove);
    return li;
};

/** Reads the list from the plugin and draws it. */
const load = async () => {
    if (!plugin.state().user) return;
    try {
        const page = await plugin.call("items", { page: { first: wanted, after: null, last: null, before: null } });
        const rows = page.edges.map((edge) => row(edge.node));
        if (rows.length === 0) {
            const empty = document.createElement("li");
            empty.className = "empty";
            empty.textContent = "Nothing to do. Add the first thing above.";
            rows.push(empty);
        }
        list.replaceChildren(...rows);
        more.hidden = !page.pageInfo.hasNextPage;
    } catch (error) {
        say((error as Error).message, true);
    }
};

// ---------------------------------------------------------------------------
// Telling the plugin what the person did
// ---------------------------------------------------------------------------

/**
 * Runs one command and says what became of it.
 *
 * A command resolves when its transaction is IN A BLOCK, not when it was
 * sent, so "Working…" is shown meanwhile and nothing is drawn as done
 * before it is. The list is not touched here: the plugin says `changed`
 * when it has changed, and the page reads it again then (see below).
 */
const act = async (command: () => Promise<string>) => {
    say("Working…");
    try {
        say(`${await command()}.`);
        return true;
    } catch (error) {
        // The plugin's sentence, or the service's: "you have no such item".
        say((error as Error).message, true);
        // What is drawn may no longer be true (a box was ticked): read again.
        void load();
        return false;
    }
};

form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const text = input.value.trim();
    if (!text) return;
    const button = form.querySelector("button")!;
    button.disabled = true;
    if (await act(() => plugin.call("add", { text }))) input.value = "";
    button.disabled = false;
    input.focus();
});

part<HTMLButtonElement>("load-more").addEventListener("click", () => {
    wanted += ROWS;
    void load();
});

// The plugin's event: something changed the list (this page, or another
// view of the app on this device). Subscribe BEFORE the first read, so that
// nothing falls between the two.
plugin.on("changed", () => void load());

// ---------------------------------------------------------------------------
// Who is signed in
// ---------------------------------------------------------------------------

part<HTMLButtonElement>("sign-in").addEventListener("click", () => void account.signIn());

/** Shows the page for `user` ("" for nobody). */
const show = (user: string) => {
    form.hidden = !user;
    welcome.hidden = !!user;
    if (!user) {
        who.replaceChildren();
        list.replaceChildren();
        more.hidden = true;
        return;
    }
    const out = document.createElement("button");
    out.type = "button";
    out.className = "quiet";
    out.textContent = "Sign out";
    out.addEventListener("click", () => void account.signOut());
    who.replaceChildren(accountName(user), " ", out);
    void load();
};

// `onState` is called at once and at every change: the plugin starting,
// somebody signing in. A list that was read for one account is never left
// on screen for another: `show` clears or reads again.
let shown: string | undefined;
plugin.onState((state) => {
    if (state.status === "starting") return;
    if (state.user !== shown) {
        shown = state.user;
        say("");
        show(state.user);
    }
    if (state.status !== "live" && state.reason) say(state.reason);
});

// The plugin was started again (or another account signed in elsewhere):
// whatever was read before is void. Read again.
plugin.onSession(() => void load());
