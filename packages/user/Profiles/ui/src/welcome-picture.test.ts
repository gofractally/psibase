// THE WELCOME PAGE SHOWS THE PICTURE THE ACCOUNT ALREADY HAS (welcome.html, src/welcome.ts), from the address the
// node is asked for. The page as it is written, drawn in happy-dom and handed its plugin's watched answer by the
// test: no browser, no plugin, no node.
//
// An account whose name does not fit an account number is written as the text of its number, `#` and thirteen
// characters (gofractally/psibase#2718), and that text is how the plugin's answer names where its picture is. In an
// address, `#` begins the part a browser keeps to itself.
import fs from "node:fs";
import path from "node:path";
import { beforeEach, expect, it, vi } from "vitest";

import type { Live, Mine } from "./hooks";

const lib = vi.hoisted(() => ({ user: "", watchers: [] as ((item: unknown) => void)[] }));
vi.mock("@psibase/common-lib", () => ({ dock: { ready: Promise.resolve(false), app: "profiles", open: () => {} } }));
vi.mock("./plugin-live", () => {
    const state = () => ({ status: "live", user: lib.user, reason: "" });
    return {
        plugin: { state, onState: (handler: (s: unknown) => void) => (handler(state()), () => {}), call: async () => null },
        watchMine: (handler: (item: unknown) => void) => (lib.watchers.push(handler), () => {}),
    };
});

const MARKUP = fs.readFileSync(path.resolve(__dirname, "../welcome.html"), "utf8");
const BODY = MARKUP.slice(MARKUP.indexOf("<body>") + 6, MARKUP.indexOf("</body>")).replace(/<script[\s\S]*?<\/script>/g, "");

/** The welcome page of `user`, handed `mine` as its plugin's answer: the address its picture is shown from (null: none). */
const pictureOf = async (user: string, mine: Partial<Mine>) => {
    lib.user = user;
    lib.watchers.length = 0;
    document.body.innerHTML = BODY;
    vi.resetModules();
    await import("./welcome");
    const item: Live<Mine> = { pending: false, followed: true, data: { account: user, displayName: "", bio: "", picture: "", pictureBlock: 0, unsavedPicture: null, provider: "", ...mine } };
    for (const watcher of lib.watchers) watcher(item);
    return document.querySelector("#face img")?.getAttribute("src") ?? null;
};
/** What a browser makes of the address: the path the node is asked for, what follows `?`, and what is never sent (from `#` on). */
const asked = (src: string | null) => {
    const url = new URL(src ?? "", "https://profiles.example");
    return { path: decodeURIComponent(url.pathname), version: url.search, kept: url.hash };
};

beforeEach(() => {
    document.body.innerHTML = "";
});

it("the picture a person whose name is hashed already has is shown from an address the node is asked for whole", async () => {
    expect(asked(await pictureOf("tkbznonku", { picture: "/avatar/#lahl5g6q6hxia", pictureBlock: 7 }))).toEqual({ path: "/avatar/#lahl5g6q6hxia", version: "?v=7", kept: "" });
    expect(asked(await pictureOf("tkbznonku", { picture: "/avatar/#lahl5g6q6hxia", pictureBlock: 0 }))).toEqual({ path: "/avatar/#lahl5g6q6hxia", version: "", kept: "" });
    // (Another such account: its own address.)
    expect(asked(await pictureOf("mhcfhrdpw", { picture: "/avatar/#ofv5wkvollsqa", pictureBlock: 7 })).path).toBe("/avatar/#ofv5wkvollsqa");
});

it("a name that reads back: the address it had; no picture: none is asked for", async () => {
    expect(await pictureOf("tkaghnhqw", { picture: "/avatar/tkaghnhqw", pictureBlock: 7 })).toBe("/avatar/tkaghnhqw?v=7");
    expect(await pictureOf("tkaghnhqw", { picture: "/avatar/tkaghnhqw", pictureBlock: 0 })).toBe("/avatar/tkaghnhqw");
    expect(await pictureOf("tkaghnhqw", {})).toBeNull();
});

it.each([
    ["two slashes at its start, which begin a host", "//host/x"],
    ["a part that cannot be written as an address: one half of a character pair, alone", "/avatar/\ud800"],
])("a picture said with text that is no path of one (%s) is not shown: no image, and nothing is thrown", async (_what, picture) => {
    expect(await pictureOf("alice", { picture, pictureBlock: 7 })).toBeNull();
});
