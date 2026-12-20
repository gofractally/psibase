// @vitest-environment happy-dom
//
// The page itself over the plugin mocked at the page's contract
// (test/fake-plugin.ts, which holds what it last read as the plugin does):
// what each screen draws from what its watches are answered, what a press
// becomes as a call of the plugin, and WHEN the plugin is told to read.
import fs from "node:fs";
import path from "node:path";
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { WORDS_A_MANAGER_READS } from "../../../CommonApi/common/packages/common-lib/src/quiet-field";
import { FakePlugin, NOON, id, letter } from "@/test/fake-plugin";

import { App, TO_WORDS } from "./app";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let host: HTMLElement;
let root: Root;
let plugin: FakePlugin;
/** Who the page asked to be told when it is shown again, and whether it stopped listening. */
let shown: { handler: () => void; stopped: boolean }[];
/** The page comes to the front again. */
const comesToFront = async () => {
    await act(async () => shown.filter((entry) => !entry.stopped).forEach((entry) => entry.handler()));
    await settle();
};

const settle = async () => {
    for (let turn = 0; turn < 5; turn++) await act(async () => void (await Promise.resolve()));
};

const draw = async (place = "") => {
    await act(async () => {
        root.render(
            <App
                plugin={plugin}
                onShown={(handler) => {
                    const entry = { handler, stopped: false };
                    shown.push(entry);
                    return () => void (entry.stopped = true);
                }}
                now={() => NOON}
                place={place}
            />,
        );
    });
    await settle();
};

const $ = <T extends Element = HTMLElement>(selector: string) => host.querySelector<T>(selector);
const $$ = (selector: string) => [...host.querySelectorAll<HTMLElement>(selector)];
const button = (words: string) => $$("button").find((b) => b.textContent?.trim() === words);
const press = async (element: Element | null | undefined) => {
    expect(element, "what is pressed is on the page").toBeTruthy();
    await act(async () => void (element as HTMLElement).click());
    await settle();
};
/** Typing into a field of React's: the value is set as a browser sets it, and React is told. */
const type = async (element: Element | null, text: string) => {
    const field = element as HTMLInputElement | HTMLTextAreaElement;
    const proto = field instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    await act(async () => {
        Object.getOwnPropertyDescriptor(proto, "value")!.set!.call(field, text);
        field.dispatchEvent(new Event("input", { bubbles: true }));
    });
};
const view = () => $(".mail")?.getAttribute("data-view");

beforeEach(() => {
    host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    plugin = new FakePlugin();
    shown = [];
});
afterEach(() => {
    act(() => root.unmount());
    host.remove();
});

describe("the inbox", () => {
    it("lists the letters with who wrote, the subject, how each begins and when", async () => {
        plugin.inboxLetters = [letter(1, "alice", "Lunch on Friday", "Shall we meet at noon?\nBring the map."), letter(2, "carol", "", "hello", { unread: false })];
        await draw();
        const rows = $$(".row");
        expect(rows).toHaveLength(2);
        expect(rows[0].querySelector(".who")?.textContent).toBe("alice");
        expect(rows[0].querySelector(".subject")?.textContent).toBe("Lunch on Friday");
        expect(rows[0].querySelector(".first")?.textContent).toBe("Shall we meet at noon?");
        expect(rows[0].querySelector(".when")?.textContent).toMatch(/\d/);
        expect(rows[0].hasAttribute("data-unread")).toBe(true);
        expect(rows[1].querySelector(".subject")?.textContent).toBe("(no subject)");
        expect(rows[1].hasAttribute("data-unread")).toBe(false);
        expect($(".folder .count")?.textContent).toBe("1");
        expect(view()).toBe("list");
        // The inbox is watched, and that is all: the page called nothing.
        expect(plugin.opened).toEqual(["inbox"]);
        expect(plugin.calls).toEqual([]);
    });

    it("says so in plain words when there is nothing, and when some could not be opened", async () => {
        await draw();
        expect($(".list .empty")?.textContent).toContain("No letters yet.");
        expect($(".list .empty")?.textContent).toContain("When somebody writes to you");
        expect($(".pane .empty")?.textContent).toBe("Choose a letter to read it.");
        expect($(".unopened")).toBeNull();
        plugin.unopened = 2;
        await press(button("Check"));
        expect($(".unopened")?.textContent).toBe("2 letters could not be opened on this device.");
        expect(plugin.calls.map((call) => call.method)).toEqual(["check"]);
    });

    it("shows a new letter only once the plugin read again: at the front again, at another place in it, at Check", async () => {
        await draw();
        expect(shown).toHaveLength(1);
        const arrives = (n: number) => plugin.inboxLetters.unshift(letter(n, "alice", `Letter ${n}`, "just in"));
        const rows = () => $$(".row").length;
        // A letter is written elsewhere. Nothing tells the page, and the page asks nothing by itself.
        arrives(1);
        await settle();
        expect([rows(), plugin.calls.length]).toEqual([0, 0]);
        // THE PAGE COMES TO THE FRONT: one check, and the letter is there.
        await comesToFront();
        expect([rows(), plugin.count("check")]).toEqual([1, 1]);
        // ANOTHER PLACE IN THE PAGE: the other folder, and back.
        arrives(2);
        await press(button("Sent"));
        expect(plugin.count("check")).toBe(2);
        arrives(3);
        await press(host.querySelector(".folder"));
        expect([rows(), plugin.count("check")]).toEqual([3, 3]);
        // Back from a letter.
        await press($(".row"));
        arrives(4);
        expect(plugin.count("check")).toBe(3);
        await press(button("Back"));
        expect([rows(), plugin.count("check")]).toEqual([4, 4]);
        // THE PERSON'S PRESS.
        arrives(5);
        await press(button("Check"));
        expect([rows(), plugin.count("check")]).toEqual([5, 5]);
        // Nothing but checks and the one letter opened was ever called, and with the page gone nothing listens or watches.
        expect(plugin.calls.map((call) => call.method).filter((method) => method !== "check")).toEqual(["mark_read"]);
        act(() => root.unmount());
        expect(shown.map((entry) => entry.stopped)).toEqual([true]);
        expect(plugin.open()).toEqual([]);
        root = createRoot(host);
    });

    it("does nothing because time passed: no timer and no period anywhere in the page", () => {
        for (const file of ["app.tsx", "main.tsx", "live.ts", "lib.ts", "plugin.ts"]) {
            const source = fs.readFileSync(path.join(__dirname, file), "utf8").replace(/\/\*[\s\S]*?\*\//g, "").replace(/^\s*\/\/.*$/gm, "");
            expect(source, file).not.toMatch(/setInterval|setTimeout|requestAnimationFrame|\.every\(|\bevery=|_MS\b/);
        }
    });

    it("marks itself not live, with the time of the read that is shown beside the mark", async () => {
        plugin.inboxLetters = [letter(1, "alice", "Lunch", "at noon")];
        // (The plugin read at 12:07 UTC by the device's clock; the hour is the device's zone's, the minutes are not.)
        plugin.clock = NOON + 7 * 60_000;
        await draw();
        expect($('.as-of [data-testid="not-live"]')?.textContent).toBe("Not live");
        expect($(".as-of time")?.textContent).toMatch(/^as of \d+:07/);
        // A check at 12:31: the time is that read's.
        plugin.clock = NOON + 31 * 60_000;
        await press(button("Check"));
        expect($(".as-of time")?.textContent).toMatch(/^as of \d+:31/);
        // The letters sent say their own: read when that folder was first shown.
        plugin.clock = NOON + 44 * 60_000;
        await press(button("Sent"));
        expect($('.as-of [data-testid="not-live"]')?.textContent).toBe("Not live");
        expect($(".as-of time")?.textContent).toMatch(/^as of \d+:44/);
    });

    it("says so plainly when it cannot be read, with how behind Details", async () => {
        plugin.inboxFails = "the vault is locked in this browser";
        await draw();
        const trouble = $(".list > .trouble")!;
        expect(trouble.querySelector("p")?.textContent).toBe("Your letters could not be read just now.");
        expect(trouble.querySelector("details summary")?.textContent).toBe("Details");
        expect(trouble.querySelector("details")?.hasAttribute("open")).toBe(false);
        expect(trouble.querySelector("details p")?.textContent).toContain("vault is locked");
        // Not "opening", not "no letters", and no time of a read there was none of.
        expect($(".list .empty")).toBeNull();
        expect($(".as-of time")).toBeNull();
        // It can be read again: a press, and the letters are there and the trouble is gone.
        plugin.inboxFails = null;
        plugin.inboxLetters = [letter(1, "alice", "Lunch", "at noon")];
        await press(button("Check"));
        expect($$(".row")).toHaveLength(1);
        expect($(".trouble")).toBeNull();
    });

    it("keeps showing what it has when a check fails, and says so beside the time of the read it shows", async () => {
        plugin.inboxLetters = [letter(1, "alice", "Lunch", "at noon")];
        plugin.clock = NOON + 7 * 60_000;
        await draw();
        plugin.inboxLetters.unshift(letter(2, "carol", "Maps", "bring one"));
        plugin.inboxFails = "the vault is locked in this browser";
        plugin.clock = NOON + 31 * 60_000;
        await press(button("Check"));
        expect($$(".row .subject").map((row) => row.textContent)).toEqual(["Lunch"]);
        expect($(".as-of time")?.textContent).toMatch(/^as of \d+:07/);
        expect($(".as-of .trouble p")?.textContent).toBe("Not checked just now.");
        expect($(".as-of .trouble details p")?.textContent).toContain("vault is locked");
        expect($(".list > .trouble")).toBeNull();
        expect((button("Check") as HTMLButtonElement).disabled).toBe(false);
        // The next check that reads: the failure is said no longer.
        plugin.inboxFails = null;
        await press(button("Check"));
        expect($$(".row .subject").map((row) => row.textContent)).toEqual(["Maps", "Lunch"]);
        expect($(".trouble")).toBeNull();
        expect($(".as-of time")?.textContent).toMatch(/^as of \d+:31/);
    });
});

describe("a watch that is over", () => {
    it("leaves what was shown where it is, and says in plain words that it could not be read", async () => {
        plugin.inboxLetters = [letter(1, "alice", "Lunch", "at noon")];
        plugin.sentLetters = [letter(2, "bob", "Maps", "bring one", { to: "carol", unread: false })];
        await draw();
        await act(async () => plugin.end("inbox", "the session ended"));
        expect($$(".row .subject").map((row) => row.textContent)).toEqual(["Lunch"]);
        expect($(".list > .trouble p")?.textContent).toBe("Your letters could not be read just now.");
        expect($(".list > .trouble details p")?.textContent).toBe("the session ended");
        // The letters sent have their own words, and the inbox's trouble is not said over them.
        await press(button("Sent"));
        expect($(".list > .trouble")).toBeNull();
        await act(async () => plugin.end("sent", "too many are open"));
        expect($$(".row .subject").map((row) => row.textContent)).toEqual(["Maps"]);
        expect($(".list > .trouble p")?.textContent).toBe("The letters you sent could not be read just now.");
        expect($(".list > .trouble details p")?.textContent).toBe("too many are open");
    });
});

describe("a letter", () => {
    it("opens with its text as text, is marked read on the device, and signs nothing", async () => {
        const markup = '<img src=x onerror="alert(1)"> <b>bold</b> [link](javascript:alert(1))\n\nsecond paragraph';
        plugin.inboxLetters = [letter(1, "alice", "Lunch <i>on</i> Friday", markup)];
        await draw();
        await press($(".row"));
        expect(view()).toBe("letter");
        const page = $(".letter")!;
        expect(page.querySelector("h1")?.textContent).toBe("Lunch <i>on</i> Friday");
        expect(page.querySelector(".meta .who")?.textContent).toBe("From alice");
        // THE TEXT IS A TEXT NODE: exactly what was written, and no element was made from it.
        const body = page.querySelector(".body")!;
        expect(body.textContent).toBe(markup);
        expect(body.children).toHaveLength(0);
        expect(page.querySelector("h1")!.children).toHaveLength(0);
        expect(host.querySelector("img, b, i, a")).toBeNull();
        // Opening: one call that keeps it on the device, and nothing that sends. Its text is that letter's own watch.
        expect(plugin.calls).toEqual([{ method: "mark_read", args: { id: id(1) } }]);
        expect(plugin.opened).toEqual(["inbox", `letter ${id(1)}`]);
        expect($(".row")?.hasAttribute("data-unread")).toBe(false);
        expect($(".folder .count")).toBeNull();
        // Opening it again asks nothing.
        await press(button("Back"));
        expect(view()).toBe("list");
        await press($(".row"));
        expect(plugin.count("mark_read")).toBe(1);
    });
});

describe("a letter's text", () => {
    it("is never another letter's: until the plugin has said it, there is none", async () => {
        plugin.inboxLetters = [letter(1, "alice", "Lunch", "at noon"), letter(2, "carol", "Maps", "bring one")];
        await draw();
        await press($$(".row")[0]);
        expect($(".letter .body")?.textContent).toBe("at noon");
        await press(button("Back"));
        // (The second letter's watch is opened and not answered yet.)
        plugin.late = true;
        await press($$(".row")[1]);
        expect($(".letter h1")?.textContent).toBe("Maps");
        expect($(".letter .body")?.textContent).toBe("");
        await act(async () => plugin.push());
        expect($(".letter .body")?.textContent).toBe("bring one");
        // And the first letter's watch was let go of when it was left.
        expect(plugin.open()).toEqual(["inbox", `letter ${id(2)}`]);
    });
});

describe("a letter's own place", () => {
    it("opens that letter when the inbox is read, as a press on its row does, and once", async () => {
        plugin.inboxLetters = [letter(1, "alice", "Lunch", "at noon"), letter(2, "carol", "Maps", "bring one")];
        await draw(`/l/${id(2)}`);
        expect(view()).toBe("letter");
        expect($(".letter")?.getAttribute("data-letter")).toBe(id(2));
        expect($(".letter h1")?.textContent).toBe("Maps");
        // Opened: it is marked read on the device, that one and no other.
        expect(plugin.calls).toEqual([{ method: "mark_read", args: { id: id(2) } }]);
        expect($$(".row").map((row) => row.hasAttribute("data-unread"))).toEqual([true, false]);
        // Back to the list, and the inbox is read again when the page is shown again: the address does not open it again.
        await press(button("Back"));
        expect(view()).toBe("list");
        await comesToFront();
        expect(plugin.count("check")).toBe(2);
        expect(view()).toBe("list");
        expect(plugin.count("mark_read")).toBe(1);
    });

    it("is the list where the account has no such letter, and nothing is marked or said", async () => {
        plugin.inboxLetters = [letter(1, "alice", "Lunch", "at noon")];
        await draw(`/l/${id(7)}`);
        expect(view()).toBe("list");
        expect(plugin.calls).toEqual([]);
        expect($$(".row").map((row) => row.hasAttribute("data-unread"))).toEqual([true]);
        expect($(".trouble")).toBeNull();
    });

    it("is the app's front at any other address", async () => {
        plugin.inboxLetters = [letter(1, "alice", "Lunch", "at noon")];
        for (const place of ["/", "", `/l/${id(1).slice(1)}`, `/x/${id(1)}`, `/l/${id(1)}/more`]) {
            // (A page drawn anew each time: the address is read when the page opens.)
            await act(async () => root.unmount());
            root = createRoot(host);
            plugin.calls = [];
            await draw(place);
            expect(view(), place).toBe("list");
            expect(plugin.count("mark_read"), place).toBe(0);
        }
    });
});

describe("writing a letter", () => {
    it("takes who it is for as a name while it is typed, and one press on Send is one send", async () => {
        await draw();
        await press(button("Compose"));
        expect(view()).toBe("compose");
        expect($(".compose h2")?.textContent).toBe("New letter");
        const send = () => button("Send") as HTMLButtonElement;
        expect(send().disabled).toBe(true);
        expect($(".send .note")?.textContent).toBe("Say who the letter is for.");

        await type($("input.to"), " @Alice ");
        expect($<HTMLInputElement>("input.to")!.value).toBe("alice");
        await type($("input.subject"), "Lunch");
        await type($("textarea.text"), "Shall we?\nNoon.");
        expect(send().disabled).toBe(false);
        expect($(".send .note")?.textContent).toBe("Sealed: only you and alice can read it.");

        // TWO PRESSES while the first is on its way: one send.
        plugin.holding = true;
        await act(async () => {
            send().click();
            send().click();
        });
        await settle();
        expect(button("Sending…")?.hasAttribute("disabled")).toBe(true);
        expect($<HTMLInputElement>("input.to")!.disabled).toBe(true);
        plugin.holding = false;
        await act(async () => plugin.hold?.());
        await settle();
        expect(plugin.count("send")).toBe(1);
        expect(plugin.calls.find((call) => call.method === "send")?.args).toEqual({ to: "alice", subject: "Lunch", body: "Shall we?\nNoon.", in_reply_to: "" });
        expect(view()).toBe("list");
        expect($(".said")?.textContent).toBe("Sent to alice.");

        // SENT shows it, addressed.
        await press(button("Sent"));
        const row = $(".row")!;
        expect(row.querySelector(".who")?.textContent).toBe("To: alice");
        expect(row.querySelector(".subject")?.textContent).toBe("Lunch");
        await press(row);
        expect($(".letter .meta .who")?.textContent).toBe("To alice");
        expect($(".letter .body")?.textContent).toBe("Shall we?\nNoon.");
        expect(button("Reply"), "a letter of one's own is not answered").toBeUndefined();
        expect(plugin.count("mark_read")).toBe(0);
    });

    it("shows a letter that is being sent among the letters sent, marked, until it is stored: by the watch alone", async () => {
        await draw();
        await press(button("Sent"));
        expect($(".list .empty")?.textContent).toContain("You have not sent a letter yet.");
        await press(button("Compose"));
        await type($("input.to"), "alice");
        await type($("input.subject"), "Lunch");
        await type($("textarea.text"), "Shall we?");
        plugin.holding = true;
        const before = plugin.calls.length;
        await press(button("Send"));
        // ON ITS WAY: the row is there, marked, with no time of its own yet.
        expect($$(".row").map((row) => [row.querySelector(".subject")?.textContent, row.hasAttribute("data-pending"), row.querySelector(".when")?.textContent])).toEqual([["Lunch", true, "Sending…"]]);
        plugin.holding = false;
        await act(async () => plugin.hold?.());
        await settle();
        // STORED: the same letter, not marked, with its time; and the page read nothing for it.
        const rows = $$(".row");
        expect(rows.map((row) => [row.querySelector(".subject")?.textContent, row.hasAttribute("data-pending")])).toEqual([["Lunch", false]]);
        expect(rows[0].querySelector("time.when")?.textContent).toMatch(/\d/);
        expect(plugin.calls.slice(before).map((call) => call.method)).toEqual(["send"]);
    });

    it("a reply goes to the writer and names the letter it answers", async () => {
        plugin.inboxLetters = [letter(5, "alice", "Lunch on Friday", "Shall we?")];
        await draw();
        await press($(".row"));
        await press(button("Reply"));
        expect($(".compose h2")?.textContent).toBe("Reply");
        expect($<HTMLInputElement>("input.to")!.value).toBe("alice");
        expect($<HTMLInputElement>("input.subject")!.value).toBe("Re: Lunch on Friday");
        await type($("textarea.text"), "Noon is good.");
        await press(button("Send"));
        expect(plugin.calls.find((call) => call.method === "send")?.args).toEqual({ to: "alice", subject: "Re: Lunch on Friday", body: "Noon is good.", in_reply_to: id(5) });
    });

    it("says plainly when the other person cannot be written to, keeps the draft, and sends nothing twice", async () => {
        await draw();
        await press(button("Compose"));
        await type($("input.to"), "dave");
        await type($("textarea.text"), "hello");
        for (const [state, words] of [
            [2, "dave cannot get letters yet. They need to use their account on this network once first."],
            [3, "Nobody here is called dave."],
            [4, "dave's safety details have changed. Look at the change in your account before you write to them."],
        ] as const) {
            plugin.sendState = state;
            await press(button("Send"));
            expect($(".compose .trouble p")?.textContent).toBe(words);
            expect($(".compose .trouble details")).toBeNull();
            expect(view()).toBe("compose");
            expect($<HTMLTextAreaElement>("textarea.text")!.value).toBe("hello");
        }
        // A failure: plain words, the plugin's own behind Details, and the draft is still there.
        plugin.sendFails = new Error("declined: you did not let mail keep files for you");
        await press(button("Send"));
        expect($(".compose .trouble p")?.textContent).toBe("The letter was not sent. Nothing was lost: try again.");
        expect($(".compose .trouble details p")?.textContent).toContain("declined");
        expect($<HTMLTextAreaElement>("textarea.text")!.value).toBe("hello");
        // To oneself: Send cannot be pressed.
        await type($("input.to"), "bob");
        expect((button("Send") as HTMLButtonElement).disabled).toBe(true);
        expect($(".send .note")?.textContent).toBe("A letter goes to somebody else.");
        // Discard: back to the list, and nothing more was sent.
        const sends = plugin.count("send");
        await press(button("Discard"));
        expect(view()).toBe("list");
        expect(plugin.count("send")).toBe(sends);
    });

    it("has fields no password manager takes for a sign-in, and none inside a form", async () => {
        await draw();
        await press(button("Compose"));
        const to = $<HTMLInputElement>("input.to")!;
        expect(to.getAttribute("placeholder")).toBe(TO_WORDS.example);
        expect(to.getAttribute("autocomplete")).toBe("off");
        expect(to.getAttribute("autocapitalize")).toBe("none");
        expect(to.getAttribute("data-1p-ignore")).toBe("true");
        expect(to.getAttribute("data-form-type")).toBe("other");
        for (const field of $$("input, textarea")) {
            expect(field.hasAttribute("name")).toBe(false);
            expect(field.hasAttribute("id")).toBe(false);
            for (const said of [field.getAttribute("placeholder"), field.getAttribute("aria-label")]) expect(said ?? "").not.toMatch(WORDS_A_MANAGER_READS);
        }
        expect(host.querySelector("form")).toBeNull();
    });
});

describe("who is signed in", () => {
    it("asks the plugin nothing for nobody, has no sign-in of its own, and reads again as another account", async () => {
        plugin.user = "";
        await draw();
        expect($(".signed-out")?.textContent).toBe("Sign in to read your letters.");
        // Signing in is Home's: no button here, at all.
        expect($$("button")).toHaveLength(0);
        expect(plugin.calls).toEqual([]);
        expect(plugin.opened).toEqual([]);
        // Another account: what was read is void, and the inbox is read as that account.
        plugin.user = "carol";
        plugin.session = 2;
        plugin.inboxLetters = [letter(1, "alice", "For carol", "x")];
        await act(async () => plugin.tell());
        await settle();
        expect($$(".row")).toHaveLength(1);
        expect(plugin.opened).toEqual(["inbox"]);
        expect(plugin.open()).toEqual(["inbox"]);
        expect(plugin.calls).toEqual([]);
    });

    it("starts nothing at an address of its own: the page's entry reaches the plugin only as a frame of Home", () => {
        const entry = fs.readFileSync(path.join(__dirname, "main.tsx"), "utf8").replace(/^\s*\/\/.*$/gm, "");
        // Everything that reaches the account, the plugin or the dock is inside `start`, and `start` runs only when not the top.
        const outside = entry.slice(0, entry.indexOf("const start = ")) + entry.slice(entry.indexOf("if (!onlyInHome())"));
        expect(outside).not.toMatch(/account\.|clientPlugin\(|dock\.|createRoot\(|switchTo|supervisor/i);
        expect(entry).toMatch(/\nif \(!onlyInHome\(\)\) start\(\);\n/);
        expect(entry.match(/\bstart\(\)/g)).toHaveLength(1);
        expect(entry + fs.readFileSync(path.join(__dirname, "app.tsx"), "utf8")).not.toMatch(/switchTo|onSignIn|Supervisor|<iframe/);
    });
});

describe("what the person is told", () => {
    it("has no word of how it is done, anywhere on the page's source but behind Details", () => {
        const source = fs.readFileSync(path.join(__dirname, "app.tsx"), "utf8") + fs.readFileSync(path.join(__dirname, "lib.ts"), "utf8");
        // (What is shown: text between tags, and the words in quotes and templates. Comments are not shown.)
        const shown = source
            .replace(/\/\*[\s\S]*?\*\//g, "")
            .replace(/^\s*\/\/.*$/gm, "")
            .replace(/\{\/\*[\s\S]*?\*\/\}/g, "");
        const said = [...[...shown.matchAll(/>([^<>{}]+)</g)].filter((m) => !/[;=]/.test(m[1])), ...shown.matchAll(/"([^"\n]*)"/g), ...shown.matchAll(/`([^`\n]*)`/g)].map((m) => m[1]).filter((text) => /[A-Za-z]{3,} [A-Za-z]/.test(text));
        expect(said.length).toBeGreaterThan(15);
        for (const text of said) expect(text, text).not.toMatch(/\b(ipfs|cid|pssz|pjson|transaction|content root|host|plugin|vault|key|notice)\b/i);
    });

    it("is laid out as one column on a narrow frame: the list, and then the letter", () => {
        const css = fs.readFileSync(path.join(__dirname, "mail.css"), "utf8");
        const narrow = css.slice(css.indexOf("@media (max-width: 700px)"));
        expect(narrow).toContain("grid-template-columns: 1fr;");
        expect(narrow).toMatch(/\.mail\[data-view="letter"\] \.list,[\s\S]*display: none;/);
        expect(narrow).toMatch(/\.pane \{\s*display: none;/);
        // What is pressed is 44 px at least.
        expect(css).toMatch(/button \{[^}]*min-height: 44px;[^}]*min-width: 44px;/);
        // Both schemes, and none forced.
        expect(css).toContain(".dark {");
        expect(css).not.toMatch(/color-scheme:\s*(dark|light)\s*;/);
    });
});

// ONE LETTER THAT CANNOT BE DRAWN costs its own row and nothing else (issue 2836). The values are written by
// hand: a subject that is no text, and a letter's text that is no text, neither of which the page's types allow.
describe("a letter that cannot be drawn", () => {
    it("says so in its own row, keeps what the machinery said behind Details, and the other rows stay", async () => {
        plugin.inboxLetters = [letter(1, "alice", "Lunch on Friday", "noon?"), letter(2, "mallory", null as unknown as string, "x"), letter(3, "dave", "Maps", "the old one")];
        await draw();
        let items = $$(".rows > li");
        expect(items).toHaveLength(3);
        expect(items[0].querySelector(".row .who")?.textContent).toBe("alice");
        expect(items[0].querySelector(".row .subject")?.textContent).toBe("Lunch on Friday");
        expect(items[2].querySelector(".row .who")?.textContent).toBe("dave");
        expect(items[2].querySelector(".row .subject")?.textContent).toBe("Maps");
        expect($$(".row")).toHaveLength(2);
        expect(items[1].querySelector(".row")).toBeNull();
        expect(items[1].querySelector(".trouble > p")?.textContent).toBe("This letter cannot be shown.");
        // What the machinery said is kept where a refusal's detail is: that null has no `trim`.
        expect(items[1].querySelector(".trouble details p")?.textContent).toMatch(/null/);
        expect(items[1].querySelector(".trouble details p")?.textContent).toMatch(/trim/);
        // The rest of the page is the page: the folder, its count, and a row that still opens.
        expect($(".list h2")?.textContent).toBe("Inbox");
        expect($(".folder .count")?.textContent).toBe("3");
        // THE NEXT READ says the letter with a subject that is one: its row is drawn, and nothing is left of the refusal.
        plugin.inboxLetters = [letter(1, "alice", "Lunch on Friday", "noon?"), letter(2, "mallory", "Mended", "x"), letter(3, "dave", "Maps", "the old one")];
        await press(button("Check"));
        expect($$(".row").map((row) => row.querySelector(".subject")?.textContent)).toEqual(["Lunch on Friday", "Mended", "Maps"]);
        expect($(".rows .trouble")).toBeNull();
        items = $$(".rows > li");
        await press(items[2].querySelector(".row"));
        expect(view()).toBe("letter");
        expect($(".letter h1")?.textContent).toBe("Maps");
    });

    it("says so where the letter would be read, with the way back, and the list stays", async () => {
        plugin.inboxLetters = [letter(1, "alice", "Lunch on Friday", "noon?"), { ...letter(2, "mallory", "Open me", "please"), body: {} as unknown as string }];
        await draw();
        expect($$(".row")).toHaveLength(2);
        await press($$(".row")[1]);
        expect(view()).toBe("letter");
        expect($(".pane .letter h1")).toBeNull();
        expect($(".pane .trouble > p")?.textContent).toBe("This letter cannot be shown.");
        expect($(".pane .trouble details p")?.textContent).toMatch(/Objects are not valid as a React child/);
        expect($$(".row")).toHaveLength(2);
        expect($$(".row")[0].querySelector(".who")?.textContent).toBe("alice");
        // Another letter is read in the same place: one letter's refusal is not the next one's.
        await press(button("Back"));
        expect(view()).toBe("list");
        // And where the list is beside the letter, by a press on another row with no way back taken first.
        await press($$(".row")[1]);
        expect($(".pane .trouble > p")?.textContent).toBe("This letter cannot be shown.");
        await press($$(".row")[0]);
        expect($(".pane .trouble")).toBeNull();
        expect($(".pane .letter h1")?.textContent).toBe("Lunch on Friday");
        expect($(".pane .letter .body")?.textContent).toBe("noon?");
    });
});
