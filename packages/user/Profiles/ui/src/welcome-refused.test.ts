// THE WELCOME PAGE SAYS THE CHAIN'S REFUSAL FOR WANT OF RESOURCES IN PLAIN WORDS (welcome.html, src/welcome.ts,
// refused.ts), with the chain's own sentence under Details. The page as it is written, drawn in happy-dom; its
// plugin's calls are answered by the test, and the picture a chosen file becomes is the test's.
import fs from "node:fs";
import path from "node:path";
import { beforeEach, expect, it, vi } from "vitest";

const lib = vi.hoisted(() => ({ calls: [] as string[], refuse: {} as Record<string, string> }));
vi.mock("@psibase/common-lib", () => ({ dock: { ready: new Promise(() => {}), app: "profiles", open: () => {} } }));
vi.mock("./picture-file", () => ({ shrink: async () => ({ contentType: "image/jpeg", image: new Uint8Array([1, 2, 3]) }) }));
vi.mock("./plugin-live", () => {
    const state = () => ({ status: "live", user: "alice", reason: "" });
    return {
        plugin: {
            state,
            onState: (handler: (s: unknown) => void) => (handler(state()), () => {}),
            call: async (method: string) => {
                lib.calls.push(method);
                if (lib.refuse[method]) throw new Error(lib.refuse[method]);
                return null;
            },
        },
        watchMine: () => () => {},
    };
});

const MARKUP = fs.readFileSync(path.resolve(__dirname, "../welcome.html"), "utf8");
const BODY = MARKUP.slice(MARKUP.indexOf("<body>") + 6, MARKUP.indexOf("</body>")).replace(/<script[\s\S]*?<\/script>/g, "");
const REFUSAL = "chain: alice has insufficient resource balance";
const BEHIND = "The network said: alice has insufficient resource balance";

const at = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const settled = async () => {
    for (let i = 0; i < 12; i++) await Promise.resolve();
};
/** The welcome page of alice, whose plugin refuses the named calls with these words. */
const open = async (refuse: Record<string, string>) => {
    lib.calls.length = 0;
    lib.refuse = refuse;
    document.body.innerHTML = BODY;
    vi.resetModules();
    await import("./welcome");
};
const choosesPicture = async () => {
    const file = at<HTMLInputElement>("file");
    Object.defineProperty(file, "files", { configurable: true, value: [new Blob(["a file"])] });
    file.dispatchEvent(new Event("change"));
    await settled();
};
const saves = async (name: string) => {
    at<HTMLInputElement>("display-name").value = name;
    at<HTMLFormElement>("form").dispatchEvent(new Event("submit", { cancelable: true }));
    await settled();
};
/** What the page shows outside Details. */
const face = () => {
    const copy = document.body.cloneNode(true) as HTMLElement;
    copy.querySelector("#details")!.remove();
    return copy.textContent ?? "";
};

beforeEach(() => {
    document.body.innerHTML = "";
});

it("the picture refused for want of resources: plain words, the chain's own sentence under Details and not on the face of the page", async () => {
    await open({ set_picture: REFUSAL });
    await choosesPicture();
    await saves("Alice");
    expect(lib.calls).toEqual(["set_picture"]);
    expect([at("status").textContent, at("status").className]).toEqual(["Not saved: your account does not have enough resources for this picture yet.", "fine bad"]);
    expect(face()).not.toMatch(/chain:|insufficient|resource balance/);
    expect([at("details").hidden, at<HTMLDetailsElement>("details").open, at("network-said").textContent]).toEqual([false, false, BEHIND]);
});

it("the name refused for want of resources, with no picture or with the picture already kept: said of the change", async () => {
    await open({ save: REFUSAL });
    await saves("Alice");
    expect([lib.calls, at("status").textContent]).toEqual([["save"], "Not saved: your account does not have enough resources for this change yet."]);
    await open({ save: REFUSAL });
    await choosesPicture();
    await saves("Alice");
    expect([lib.calls, at("status").textContent]).toEqual([["set_picture", "save"], "Not saved: your account does not have enough resources for this change yet."]);
    expect([at("details").hidden, at("network-said").textContent]).toEqual([false, BEHIND]);
});

it("another refusal is said as it was, with no Details; and Details go when the page says something else", async () => {
    await open({ save: "chain: too many today" });
    await saves("Alice");
    expect([at("status").textContent, at("details").hidden, at("network-said").textContent]).toEqual(["Not saved: chain: too many today", true, ""]);
    await open({ save: REFUSAL });
    await saves("Alice");
    expect(at("details").hidden).toBe(false);
    lib.refuse = { save: "chain: too many today" };
    await saves("Alice");
    expect([at("status").textContent, at("details").hidden, at("network-said").textContent]).toEqual(["Not saved: chain: too many today", true, ""]);
});
