// @vitest-environment happy-dom
//
// The page itself over the plugin played at its API: what the list draws
// from the answers of the plugin's live queries, what a press becomes as a
// call of the client plugin, the plugin's own sentences under the forms,
// and (gofractally/psibase#2583) that what changes elsewhere shows by
// itself, that the page reads nothing by a call or because time passed,
// that a plugin that cannot be started and a read that failed say why and
// offer the one press that tries again, and that another account's answer
// is shown to nobody. Each of those tests names the fault in the page's
// source that it was seen to fail under.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { letGoOfIdle } from "@/lib/live";
import { saveAs } from "@/lib/save";
import { FakePlugin } from "@/test/fake-plugin";

import { App, type Dock } from "./app";

// The account menu is the host's, not this app's.
vi.mock("@shared/components/account-menu", () => ({ AccountMenu: () => null }));
const signIn = vi.fn();
vi.mock("@shared/hooks/use-connect-account", () => ({ useConnectAccount: () => ({ mutate: signIn }) }));
// The browser's part of "Save file".
vi.mock("@/lib/save", () => ({ saveAs: vi.fn() }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root;
let shownPlugin: FakePlugin | undefined;
/** The calls that would be reads: the page makes none (what it shows is a live query's answer). */
const reads = (plugin: FakePlugin) => plugin.calls.map((call) => call.method).filter((method) => ["status", "contacts", "find", "contact", "permissions", "requests", "pending_request"].includes(method));

const settle = async () => {
    for (let i = 0; i < 20; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
const show = async (plugin: FakePlugin, dock?: Dock) => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    shownPlugin = plugin;
    await act(async () => root.render(<App plugin={plugin} dock={dock} />));
    await settle();
};
const text = () => (document.body.textContent ?? "").replace(/\s+/g, " ");
const find = <T extends HTMLElement = HTMLElement>(id: string) => document.querySelector<T>(`[data-testid="${id}"]`);
const rows = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="contact-row"]'), (el) => el.dataset.account);
const row = (account: string) => document.querySelector<HTMLElement>(`[data-testid="contact-row"][data-account="${account}"]`);
const press = async (el: Element | null | undefined) => {
    expect(el).toBeTruthy();
    await act(async () => { (el as HTMLElement).click(); });
    await settle();
};
const button = (label: string, within: ParentNode = document) =>
    Array.from(within.querySelectorAll("button")).find((b) => b.textContent?.trim() === label);
const type = async (input: HTMLInputElement | null, value: string) => {
    expect(input).toBeTruthy();
    await act(async () => {
        const set = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value")!.set!;
        set.call(input, value);
        input!.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await settle();
};
const field = (id: string) => document.querySelector<HTMLInputElement>(`#${id}`);
/** An entry of the "⋯" menu. */
const menu = async (entry: string) => {
    await act(async () => {
        find("more-menu")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    });
    await settle();
    await press(Array.from(document.querySelectorAll('[role="menuitem"]')).find((item) => item.textContent?.trim() === entry));
};
const choose = async (file: File) => {
    const input = find<HTMLInputElement>("file-input")!;
    Object.defineProperty(input, "files", { value: [file], configurable: true });
    await act(async () => { input.dispatchEvent(new Event("change", { bubbles: true })); });
    await settle();
};

const alice = () =>
    new FakePlugin("alice")
        .has("carol", "Aunt Carol", "lives in Lyon", { display_name: "Carol Jones", avatar: "/avatar/carol", bio: "Gardener." })
        .has("bob", "Buddy", "owes me lunch")
        .has("dave");

beforeEach(() => {
    document.body.innerHTML = "";
    vi.mocked(saveAs).mockClear();
    signIn.mockClear();
});
afterEach(async () => {
    await act(async () => root?.unmount());
    // (What lingers is let go of: no timer of one test is left for the next.)
    if (shownPlugin) letGoOfIdle(shownPlugin);
    shownPlugin = undefined;
    vi.useRealTimers();
});

describe("the list", () => {
    it("draws the rows the plugin gives, in its order", async () => {
        const plugin = alice();
        await show(plugin);
        expect(plugin.asked("status")).toHaveLength(1);
        expect(plugin.asked("contacts").map((query) => query.variables)).toEqual([{ first: 20, prefix: "" }]);
        expect(plugin.calls).toEqual([]);
        expect(rows()).toEqual(["carol", "bob", "dave"]);
        expect(find("count")!.textContent).toBe("3 contacts · kept on this device only");
        expect(find("whoami")!.textContent).toBe("alice");
        // The user's nickname; the account and the name its profile gives; the profile's few words; the user's note.
        expect(row("carol")!.textContent).toBe("Aunt Carol@carol · Carol JonesGardener.Your note: lives in Lyon");
        // The picture: the path Profiles gave, asked for through this page's own host.
        expect(row("carol")!.querySelector("img")!.getAttribute("src")).toBe("/proxy/profiles/avatar/carol");
        // No nickname and no profile: the account; no picture: the account's identicon.
        expect(row("dave")!.textContent).toBe("dave@dave");
        expect(row("bob")!.querySelector('[data-testid="identicon"]')).not.toBeNull();
        expect(row("bob")!.querySelector("img")).toBeNull();
    });

    it("shows more while there are more", async () => {
        const plugin = new FakePlugin("alice");
        for (let i = 0; i < 25; i++) plugin.has(`friend${String(i).padStart(2, "0")}`);
        await show(plugin);
        expect(rows()).toHaveLength(20);
        await press(find("show-more"));
        expect(plugin.asked("contacts").map((query) => query.variables)).toEqual([{ first: 20, prefix: "" }, { first: 40, prefix: "" }]);
        expect(plugin.calls).toEqual([]);
        expect(rows()).toHaveLength(25);
        expect(find("show-more")).toBeNull();
    });

    it("finds by nickname as the user types", async () => {
        const plugin = alice();
        await show(plugin);
        await type(find<HTMLInputElement>("find"), "bu");
        expect(plugin.asked("contacts").at(-1)!.variables).toEqual({ first: 20, prefix: "bu" });
        expect(plugin.calls).toEqual([]);
        expect(rows()).toEqual(["bob"]);
    });

    // THE FAULT THIS CATCHES: lib/live.ts taking only the first answer of a query (`onItem` returning once there is
    // data): a contact added in another tab, or in the dock, would not show until the page is loaded again.
    it("shows a contact added in another view of this device, with no press and nothing asked", async () => {
        const plugin = alice();
        await show(plugin);
        const opened = plugin.opened.length;
        // Another tab adds erin: the same plugin does it, and tells its open queries.
        plugin.has("erin", "Erin");
        await act(async () => plugin.tell());
        await settle();
        expect(rows()).toEqual(["carol", "bob", "dave", "erin"]);
        expect(find("count")!.textContent).toBe("4 contacts · kept on this device only");
        // The page asked nothing for it: no call, and no query opened.
        expect(plugin.calls).toEqual([]);
        expect(plugin.opened.length).toBe(opened);
    });

    // THE FAULT THIS CATCHES: a timer that reads (a retry loop, a refresh on an interval): queries opened, or calls
    // made, because time passed.
    it("asks nothing because time passes", async () => {
        vi.useFakeTimers();
        const tick = async () => {
            for (let i = 0; i < 20; i++) await act(async () => { await vi.advanceTimersByTimeAsync(1); });
        };
        const plugin = alice();
        const host = document.createElement("div");
        document.body.append(host);
        root = createRoot(host);
        shownPlugin = plugin;
        await act(async () => root.render(<App plugin={plugin} />));
        await tick();
        expect(rows()).toEqual(["carol", "bob", "dave"]);
        const opened = plugin.opened.length;
        // (Ten minutes: longer than a query nobody watches lingers, and nothing is opened or called.)
        await act(async () => { await vi.advanceTimersByTimeAsync(10 * 60 * 1000); });
        await tick();
        expect(plugin.opened.length).toBe(opened);
        expect(plugin.calls).toEqual([]);
        // (And what is told meanwhile is still shown: the queries are open, not asleep.)
        plugin.has("erin", "Erin");
        await act(async () => plugin.tell());
        await tick();
        expect(rows()).toContain("erin");
    });

    // THE FAULT THIS CATCHES: hooks/use-contacts.ts waiting for the plugin to say who is signed in before it opens
    // a query: with a plugin that cannot be started the page would stay blank for ever, with nothing to press.
    it("says why the plugin could not be started and offers Try again; one press, once it can be, shows the list", async () => {
        const plugin = alice();
        plugin.unreachable = "the client plugin of contacts could not be loaded: 503";
        await show(plugin);
        expect(find("unread")!.textContent).toContain("Your contacts could not be read: the client plugin of contacts could not be loaded: 503.");
        const again = find("try-again");
        expect(again!.textContent).toBe("Try again");
        // Nothing tries by itself.
        const opened = plugin.opened.length;
        await settle();
        expect(plugin.opened.length).toBe(opened);
        plugin.unreachable = undefined;
        await press(again);
        expect(find("unread")).toBeNull();
        expect(rows()).toEqual(["carol", "bob", "dave"]);
        expect(plugin.calls).toEqual([]);
    });

    // THE FAULT THIS CATCHES: the failure's "Try again" not wired to the page's queries (`retry` not handed on): the
    // reason would be shown with nothing to press, or a button that does nothing.
    it("says why the list could not be read, and its Try again opens the queries anew", async () => {
        const plugin = alice();
        plugin.failing.contacts = "this device's storage is not answering";
        await show(plugin);
        expect(find("unread")!.textContent).toContain("Your contacts could not be read: this device's storage is not answering.");
        const opened = plugin.asked("contacts").length;
        delete plugin.failing.contacts;
        await settle();
        expect(plugin.asked("contacts").length).toBe(opened);
        await press(find("try-again"));
        expect(plugin.asked("contacts").length).toBeGreaterThan(opened);
        expect(find("unread")).toBeNull();
        expect(rows()).toEqual(["carol", "bob", "dave"]);
    });

    // THE FAULT THIS CATCHES: lib/live.ts showing whatever answer comes (the check of `user` taken out): after
    // another account signed in at the same client, the page would show the list of the account before.
    it("shows nobody an answer that names another account", async () => {
        const plugin = alice();
        plugin.answersAs = "mallory";
        await show(plugin);
        expect(rows()).toEqual([]);
        expect(text()).not.toContain("Aunt Carol");
        plugin.answersAs = undefined;
        await act(async () => plugin.tell());
        await settle();
        expect(rows()).toEqual(["carol", "bob", "dave"]);
    });

    it("says where names and pictures come from, and turns them on and off", async () => {
        const plugin = alice();
        await show(plugin);
        expect(find("profiles-line")!.textContent).toContain("Show each person's profile (name, picture, a few words)?");
        await press(button("Show them"));
        expect(plugin.made("show_profiles")).toEqual([{ on: true }]);
        expect(find("profiles-line")!.textContent).toContain("People are shown as their profiles say, from Profiles.");
        await press(button("Stop showing them"));
        expect(plugin.made("show_profiles")).toEqual([{ on: true }, { on: false }]);
        plugin.profilesOn = true;
        plugin.profilesRefused = true;
        await act(async () => plugin.tell());
        await settle();
        expect(find("profiles-line")!.textContent).toContain("Profiles has not let Contacts read people's profiles yet.");
        expect(find("profiles-line")!.querySelector("a")!.textContent).toBe("Go to Profiles");
        expect(find("profiles-line")!.querySelector("a")!.href).toContain("//profiles.");
    });
});

describe("in the dock", () => {
    it("draws no header of its own, and asks the dock for Profiles", async () => {
        const opened: string[] = [];
        const plugin = alice();
        plugin.profilesOn = true;
        plugin.profilesRefused = true;
        await show(plugin, { framed: true, ready: Promise.resolve({}), open: (app, path) => void opened.push(`${app}${path}`) });
        expect(document.querySelector("header")).toBeNull();
        expect(find("whoami")).toBeNull();
        expect(rows()).toEqual(["carol", "bob", "dave"]);
        await press(find("profiles-line")!.querySelector("a"));
        expect(opened).toEqual(["profiles/"]);
        // Profiles had not let Contacts read: the page asked once by itself (so that Profiles' question can come up), and no more.
        expect(plugin.made("show_profiles")).toEqual([{ on: true }]);
        await act(async () => plugin.tell());
        await settle();
        expect(plugin.made("show_profiles")).toEqual([{ on: true }]);
    });

    it("keeps its header at its own address", async () => {
        await show(alice(), { framed: false, ready: Promise.resolve(null), open: () => {} });
        expect(document.querySelector("header")).not.toBeNull();
    });
});

describe("nobody yet", () => {
    it("shows the empty list when the plugin counts no contacts", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        expect(text()).toContain("You have no contacts yet.");
        expect(text()).toContain("Your contacts are kept on this device only.");
        expect(text()).toContain("Contacts you kept with the old Profiles page are not carried over. Add them again here.");
        expect(find("find")).toBeNull();
        await press(button("Bring in a saved list"));
        expect(find("bring-in-form")).toBeTruthy();
    });

    it("says only to sign in when nobody is signed in", async () => {
        const plugin = new FakePlugin("");
        await show(plugin);
        expect(find("signed-out")!.textContent).toContain("Sign in to see your contacts.");
        // Nothing is asked for nobody: no call, and no query.
        expect(plugin.calls).toEqual([]);
        expect(plugin.opened).toEqual([]);
        await press(find("sign-in"));
        expect(signIn).toHaveBeenCalledTimes(1);
    });
});

describe("add, change, remove", () => {
    it("adds a contact by what was typed", async () => {
        const plugin = alice();
        plugin.accounts.add("erin");
        await show(plugin);
        await press(find("add"));
        await type(field("contact-who"), "erin");
        await type(field("contact-called"), "E");
        await type(field("note"), "from work");
        await press(button("Add"));
        expect(plugin.made("add")).toEqual([{ account: "erin", nickname: "E", note: "from work" }]);
        // Closed, and listed again on the plugin's event.
        expect(find("add-form")).toBeNull();
        expect(rows()).toEqual(["carol", "bob", "dave", "erin"]);
    });

    // THE FAULT THIS CATCHES: a command, once answered, closing whatever dialog is open (`close()` in `command`):
    // the list's live answer comes before the command's own, and a contact's form the person opened meanwhile
    // would shut under their hands.
    it("closes the form that sent a command, and not one opened while the command's answer was on its way", async () => {
        const plugin = alice();
        plugin.accounts.add("erin");
        await show(plugin);
        await press(find("add"));
        await type(field("contact-who"), "erin");
        plugin.holdCalls = true;
        await press(button("Add", find("add-form")!));
        // The list's live answer has come; the command's own has not.
        expect(rows()).toContain("erin");
        await act(async () => { find("dialog")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
        await settle();
        await press(row("bob"));
        expect(find("change-form")).not.toBeNull();
        await act(async () => plugin.release());
        await settle();
        expect(find("change-form")).not.toBeNull();
        expect(find("account")!.textContent).toBe("bob");
    });

    it("shows the plugin's sentence when it was not done", async () => {
        const plugin = alice();
        await show(plugin);
        await press(find("add"));
        await type(field("contact-who"), "bbo");
        await press(button("Add"));
        expect(plugin.made("add")).toEqual([{ account: "bbo", nickname: "", note: "" }]);
        expect(find("said")!.textContent).toBe("There is no account named bbo on this network.");
        expect(find("add-form")).toBeTruthy();
    });

    it("fills the form of a change from the row the plugin answered, and saves it", async () => {
        const plugin = alice();
        await show(plugin);
        await press(row("bob"));
        // (The row is the plugin's answer: nothing is asked to fill the form.)
        expect(reads(plugin)).toEqual([]);
        expect(plugin.asked("contact")).toEqual([]);
        expect(text()).toContain("Change a contact");
        expect(find("account")!.textContent).toBe("bob");
        expect(field("contact-called")!.value).toBe("Buddy");
        expect(field("note")!.value).toBe("owes me lunch");
        expect(text()).toContain("Added on 4 December 2026");
        await type(field("contact-called"), "Aunt Carol");
        await press(button("Save"));
        expect(find("said")!.textContent).toBe("You already call carol “Aunt Carol”. A nickname is one contact's.");
        await type(field("contact-called"), "Bobby");
        await press(button("Save"));
        expect(plugin.made("edit")).toEqual([
            { account: "bob", nickname: "Aunt Carol", note: "owes me lunch" },
            { account: "bob", nickname: "Bobby", note: "owes me lunch" },
        ]);
        expect(find("change-form")).toBeNull();
        expect(row("bob")!.textContent).toContain("Bobby");
    });

    it("opens the contact an address names (another app's \"In contacts\" link), and nothing for an account that is not one", async () => {
        window.history.replaceState(null, "", "/?contact=bob");
        const plugin = alice();
        await show(plugin);
        expect(plugin.asked("contact").map((query) => query.variables)).toEqual([{ account: "bob" }]);
        expect(reads(plugin)).toEqual([]);
        expect(text()).toContain("Change a contact");
        expect(field("contact-called")!.value).toBe("Buddy");
        expect(window.location.search).toBe("");
        await act(async () => root.unmount());
        document.body.innerHTML = "";
        window.history.replaceState(null, "", "/?contact=erin");
        await show(alice());
        expect(find("change-form")).toBeNull();
        expect(window.location.search).toBe("");
    });

    it("removes a contact after asking", async () => {
        const plugin = alice();
        await show(plugin);
        await press(row("bob"));
        await press(button("Remove"));
        expect(text()).toContain("Remove bob from your contacts?");
        expect(plugin.made("remove")).toEqual([]);
        await press(button("Keep"));
        expect(find("change-form")).toBeTruthy();
        await press(button("Remove"));
        await press(button("Remove", find("remove-confirm")!));
        expect(plugin.made("remove")).toEqual([{ account: "bob" }]);
        expect(rows()).toEqual(["carol", "dave"]);
    });
});

describe("saving the list and bringing it in", () => {
    it("hands the plugin's text to the browser as contacts.json", async () => {
        const plugin = alice();
        await show(plugin);
        await menu("Save my contacts as a file");
        expect(text()).toContain("Anyone who has the file can read your contacts' names and notes.");
        await press(button("Save file"));
        expect(plugin.made("export_list")).toEqual([{}]);
        expect(vi.mocked(saveAs).mock.calls).toEqual([["contacts.json", await plugin.call("export_list", {})]]);
    });

    it("brings in the chosen file and says what became of it", async () => {
        const plugin = alice();
        plugin.importing = {
            problem: "",
            text: "",
            added: 12,
            changed: 0,
            kept: 3,
            skipped: [
                { account: "oldfriend", problem: "no-such-account", text: "There is no account named oldfriend on this network." },
                { account: "erin", problem: "nickname-taken", text: "You already call bob “Buddy”. A nickname is one contact's." },
            ],
        };
        await show(plugin);
        await menu("Bring in a saved list");
        await choose(new File(["the text"], "contacts.json"));
        expect(find("file-name")!.textContent).toBe("contacts.json");
        await press(find("use-file"));
        await press(button("Bring in"));
        expect(plugin.made("import_list")).toEqual([{ text: "the text", replace: true }]);
        expect(text()).toContain("Brought in");
        expect(text()).toContain("12 added, 3 you already had, 2 left out.");
        expect(Array.from(document.querySelectorAll('[data-testid="left-out"]'), (el) => el.textContent)).toEqual([
            "oldfriendThere is no account named oldfriend on this network.",
            "erinYou already call bob “Buddy”. A nickname is one contact's.",
        ]);
        await press(button("Done"));
        expect(find("brought-in")).toBeNull();
    });

    it("keeps mine unless asked, and shows the plugin's sentence for a file that is not a list", async () => {
        const plugin = alice();
        await show(plugin);
        await menu("Bring in a saved list");
        await choose(new File(["{"], "notes.txt"));
        await press(button("Bring in"));
        expect(plugin.made("import_list")).toEqual([{ text: "{", replace: false }]);
        expect(find("said")!.textContent).toBe("That text is cut off or was changed: it cannot be read as a list of contacts.");
        expect(find("brought-in")).toBeNull();
    });
});

describe("apps that may look up names", () => {
    it("lists them and takes a permission back", async () => {
        const plugin = alice().allows("market");
        await show(plugin);
        await menu("Apps that may look up names");
        expect(plugin.asked("permissions")).toHaveLength(1);
        expect(reads(plugin)).toEqual([]);
        expect(find("apps")!.textContent).toContain("Apps that may look up names in your contacts");
        expect(document.querySelector('[data-testid="app-row"]')!.textContent).toBe("marketsince 2 December 2026Take it back");
        await press(button("Take it back"));
        expect(plugin.made("revoke")).toEqual([{ app: "market" }]);
        // (The live answer, after the plugin's own command.)
        expect(document.querySelector('[data-testid="app-row"]')).toBeNull();
        expect(text()).toContain("An app that is not here is asked about the first time it wants to.");
    });
});
