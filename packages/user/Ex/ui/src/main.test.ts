// The page's entry (main.tsx): read as text, as Chat's and Mail's are, AND run, with the library's own hand-over
// (its source, not played here) over a window made here and a `createRoot` that only records.
import { readFileSync } from "node:fs";
import path from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";

const read = (name: string) => readFileSync(path.resolve(__dirname, name), "utf8");
const main = read("main.tsx");
/** What runs when the file is loaded: every line that begins a statement at the left margin, imports and comments apart. */
const atLoad = main.split("\n").filter((line) => /^\S/.test(line) && !/^(import |\/\/|\}|\);)/.test(line));

/** What happened, in order: the tab was handed on (`replace <address>`), a root was made, the page was drawn. */
const seen: string[] = [];

vi.mock("@psibase/common-lib", async () => {
    // (The library looks at the page it is on when it loads: it is loaded with no page, and asked with the window below.)
    const g = globalThis as { window?: unknown };
    const w = g.window;
    delete g.window;
    const { onlyInHome } = await import("../../../CommonApi/common/packages/common-lib/src/dock");
    g.window = w;
    return { onlyInHome };
});
vi.mock("react-dom/client", () => ({
    createRoot: () => (seen.push("root"), { render: () => void seen.push("drawn") }),
}));
vi.mock("./app", () => ({ App: () => null }));

/** The entry `file` loaded in a tab at `address`: at the top of it, or in a frame. */
const load = async (file: "./main" | "./main-mock", address: string, top: boolean) => {
    const at = new URL(address);
    const w: Record<string, unknown> = {
        location: { protocol: at.protocol, host: at.host, pathname: at.pathname, search: at.search, hash: at.hash, replace: (to: string) => void seen.push("replace " + to) },
    };
    w.top = top ? w : {};
    seen.length = 0;
    vi.resetModules();
    vi.stubGlobal("window", w);
    vi.stubGlobal("document", { getElementById: () => ({}) });
    await import(file);
    return [...seen];
};
afterEach(() => vi.unstubAllGlobals());

describe("the exchange is used in Home, never at its own address", () => {
    it("NOTHING RUNS AT LOAD but the hand-over's question: the first picture is inside `start`", () => {
        expect(atLoad).toEqual(["const start = () => {", "if (!onlyInHome()) start();"]);
        expect(main).toMatch(/import \{[^}]*\bonlyInHome\b[^}]*\} from "@psibase\/common-lib";/);
        // Everything that draws or reaches the account, the plugin or the dock is inside `start`, and `start` runs once, only when not the top.
        const code = main.replace(/^\s*\/\/.*$/gm, "");
        const outside = code.slice(0, code.indexOf("const start = ")) + code.slice(code.indexOf("if (!onlyInHome())"));
        expect(outside).not.toMatch(/account\.|clientPlugin\(|dock\.|createRoot\(|switchTo|supervisor/i);
        expect(code.match(/\bstart\(\)/g)).toHaveLength(1);
    });
    it("the page has no sign-in of its own and keeps nothing for a way back from another address: no page is left for, and nothing is kept for this tab", () => {
        const page = ["main.tsx", "app.tsx", "view.ts", "plugin-live.ts", "hooks-live.ts", "components/dialogs.tsx"].map(read).join("\n");
        expect(page).not.toMatch(/switchTo|ownsTab|onSignIn|needsUser|proceed\(|sessionStorage|<iframe/);
    });
    it("AT THE TOP OF ITS TAB the tab goes to Home with the exchange open at the same place, and nothing is drawn: not before, not after", async () => {
        expect(await load("./main", "https://ex.net.example:8443/?market=2&tab=book#x", true)).toEqual(["replace https://home.net.example:8443/@ex/?market=2&tab=book#x"]);
        expect(await load("./main", "https://ex.net.example/", true)).toEqual(["replace https://home.net.example/@ex/"]);
    });
    it("in a frame the page is drawn, once, and the tab is taken nowhere", async () => {
        expect(await load("./main", "https://ex.net.example:8443/?market=2", false)).toEqual(["root", "drawn"]);
    });
});

describe("the mock is on no network", () => {
    it("its own entry draws the page where it is, at the top of a tab on a host a network's app could have, and hands the tab nowhere", async () => {
        // (The page's own entry there WOULD leave: that is why the mock has one of its own.)
        expect(await load("./main", "https://mocks.localhost:8892/?show=empty", true)).toEqual(["replace https://home.localhost:8892/@mocks/?show=empty"]);
        expect(await load("./main-mock", "https://mocks.localhost:8892/?show=empty", true)).toEqual(["root", "drawn"]);
        expect(read("main-mock.tsx").replace(/^\s*\/\/.*$/gm, "")).not.toMatch(/common-lib|onlyInHome|location/);
    });
    it("the mock is built from that entry and from no other", () => {
        const config = readFileSync(path.resolve(__dirname, "../vite.mock.config.mts"), "utf8");
        expect(config).toMatch(/const ENTRY = "\/src\/main\.tsx", MOCK_ENTRY = "\/src\/main-mock\.tsx";/);
        expect(config).toMatch(/plugins: \[mockEntry\(\), oneFile\(\)\]/);
        expect(readFileSync(path.resolve(__dirname, "../index.html"), "utf8")).toContain('<script type="module" src="/src/main.tsx"></script>');
    });
});
