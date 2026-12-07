// @vitest-environment happy-dom
//
// The page itself over the plugin mocked at its API: what the list draws
// from the plugin's answers, what a press becomes as a call of the client
// plugin, the plugin's own sentences under the forms, and that the page
// reads again when the plugin says the list changed.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { saveAs } from "@/lib/save";
import { FakePlugin } from "@/test/fake-plugin";

import { App } from "./app";

// The account menu is the host's, not this app's.
vi.mock("@shared/components/account-menu", () => ({ AccountMenu: () => null }));
const signIn = vi.fn();
vi.mock("@shared/hooks/use-connect-account", () => ({ useConnectAccount: () => ({ mutate: signIn }) }));
// The browser's part of "Save file".
vi.mock("@/lib/save", () => ({ saveAs: vi.fn() }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root;

const settle = async () => {
    for (let i = 0; i < 20; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
const show = async (plugin: FakePlugin) => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () => root.render(<App plugin={plugin} />));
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
        .has("carol", "Aunt Carol", "lives in Lyon", { display_name: "Carol Jones", avatar: "/avatar/carol" })
        .has("bob", "Buddy", "owes me lunch")
        .has("dave");

beforeEach(() => {
    document.body.innerHTML = "";
    vi.mocked(saveAs).mockClear();
    signIn.mockClear();
});
afterEach(async () => { await act(async () => root?.unmount()); });

describe("the list", () => {
    it("draws the rows the plugin gives, in its order", async () => {
        const plugin = alice();
        await show(plugin);
        expect(plugin.made("status")).toEqual([{}]);
        expect(plugin.made("contacts")).toEqual([{ page: { first: 20, after: null, last: null, before: null } }]);
        expect(rows()).toEqual(["carol", "bob", "dave"]);
        expect(find("count")!.textContent).toBe("3 contacts · kept on this device only");
        expect(find("whoami")!.textContent).toBe("alice");
        // Nickname; the account and what it says its name is; the note.
        expect(row("carol")!.textContent).toBe("Aunt Carolcarol · Carol Joneslives in Lyon");
        expect(row("carol")!.querySelector("img")!.src).toContain("//profiles.");
        expect(row("carol")!.querySelector("img")!.src).toContain("/avatar/carol");
        // No nickname: the account; no picture: the first letter.
        expect(row("dave")!.textContent).toBe("ddavedave");
        expect(row("bob")!.querySelector('[data-testid="letter"]')!.textContent).toBe("B");
    });

    it("shows more while there are more", async () => {
        const plugin = new FakePlugin("alice");
        for (let i = 0; i < 25; i++) plugin.has(`friend${String(i).padStart(2, "0")}`);
        await show(plugin);
        expect(rows()).toHaveLength(20);
        await press(find("show-more"));
        expect(plugin.made("contacts")[1]).toEqual({ page: { first: 20, after: "19", last: null, before: null } });
        expect(rows()).toHaveLength(25);
        expect(find("show-more")).toBeNull();
    });

    it("finds by nickname as the user types", async () => {
        const plugin = alice();
        await show(plugin);
        await type(find<HTMLInputElement>("find"), "bu");
        expect(plugin.made("find")).toEqual([{ prefix: "bu", page: { first: 20, after: null, last: null, before: null } }]);
        expect(rows()).toEqual(["bob"]);
    });

    it("reads again when the plugin says the list changed", async () => {
        const plugin = alice();
        await show(plugin);
        plugin.has("erin", "Erin");
        await act(async () => plugin.emit("contacts_changed", {}));
        await settle();
        expect(plugin.made("status")).toHaveLength(2);
        expect(rows()).toEqual(["carol", "bob", "dave", "erin"]);
        expect(find("count")!.textContent).toBe("4 contacts · kept on this device only");
        await act(async () => plugin.emit("requests_changed", {}));
        await act(async () => plugin.emit("permission_changed", { app: "shop" }));
        await settle();
        expect(plugin.made("status")).toHaveLength(4);
    });

    it("says where names and pictures come from, and turns them on and off", async () => {
        const plugin = alice();
        await show(plugin);
        expect(find("profiles-line")!.textContent).toContain("Show the name and picture each account gave itself?");
        await press(button("Show them"));
        expect(plugin.made("show_profiles")).toEqual([{ on: true }]);
        expect(find("profiles-line")!.textContent).toContain("Names and pictures come from Profiles.");
        await press(button("Stop showing them"));
        expect(plugin.made("show_profiles")).toEqual([{ on: true }, { on: false }]);
        plugin.profilesOn = true;
        plugin.profilesRefused = true;
        await act(async () => plugin.emit("contacts_changed", {}));
        await settle();
        expect(find("profiles-line")!.textContent).toContain("Profiles has not let Contacts read names and pictures yet.");
        expect(find("profiles-line")!.querySelector("a")!.textContent).toBe("Go to Profiles");
        expect(find("profiles-line")!.querySelector("a")!.href).toContain("//profiles.");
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
        expect(plugin.calls).toEqual([]);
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
        await type(field("account"), "erin");
        await type(field("nickname"), "E");
        await type(field("note"), "from work");
        await press(button("Add"));
        expect(plugin.made("add")).toEqual([{ account: "erin", nickname: "E", note: "from work" }]);
        // Closed, and listed again on the plugin's event.
        expect(find("add-form")).toBeNull();
        expect(rows()).toEqual(["carol", "bob", "dave", "erin"]);
    });

    it("shows the plugin's sentence when it was not done", async () => {
        const plugin = alice();
        await show(plugin);
        await press(find("add"));
        await type(field("account"), "bbo");
        await press(button("Add"));
        expect(plugin.made("add")).toEqual([{ account: "bbo", nickname: "", note: "" }]);
        expect(find("said")!.textContent).toBe("There is no account named bbo on this network.");
        expect(find("add-form")).toBeTruthy();
    });

    it("fills the form of a change from the plugin and saves it", async () => {
        const plugin = alice();
        await show(plugin);
        await press(row("bob"));
        expect(plugin.made("contact")).toEqual([{ account: "bob" }]);
        expect(text()).toContain("Change a contact");
        expect(find("account")!.textContent).toBe("bob");
        expect(field("nickname")!.value).toBe("Buddy");
        expect(field("note")!.value).toBe("owes me lunch");
        expect(text()).toContain("Added on 4 December 2026");
        await type(field("nickname"), "Aunt Carol");
        await press(button("Save"));
        expect(find("said")!.textContent).toBe("You already call carol “Aunt Carol”. A nickname is one contact's.");
        await type(field("nickname"), "Bobby");
        await press(button("Save"));
        expect(plugin.made("edit")).toEqual([
            { account: "bob", nickname: "Aunt Carol", note: "owes me lunch" },
            { account: "bob", nickname: "Bobby", note: "owes me lunch" },
        ]);
        expect(find("change-form")).toBeNull();
        expect(row("bob")!.textContent).toContain("Bobby");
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
        expect(plugin.made("permissions")).toHaveLength(1);
        expect(find("apps")!.textContent).toContain("Apps that may look up names in your contacts");
        expect(document.querySelector('[data-testid="app-row"]')!.textContent).toBe("marketsince 2 December 2026Take it back");
        await press(button("Take it back"));
        expect(plugin.made("revoke")).toEqual([{ app: "market" }]);
        // Read again on `permission_changed`.
        expect(document.querySelector('[data-testid="app-row"]')).toBeNull();
        expect(text()).toContain("An app that is not here is asked about the first time it wants to.");
    });
});
