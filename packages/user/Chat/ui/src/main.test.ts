// The page's entry (main.tsx), read as text: it cannot be loaded without a browser.
import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

const main = readFileSync(path.resolve(__dirname, "main.tsx"), "utf8");
/** What runs when the file is loaded: every line that begins a statement at the left margin, imports and comments apart. */
const atLoad = main.split("\n").filter((line) => /^\S/.test(line) && !/^(import |\/\/|\}|\);)/.test(line));

describe("Chat is used in Home, never at its own address", () => {
    it("NOTHING RUNS AT LOAD but the hand-over's question: the plugin, the peer, the router and the first picture are all inside `start`", () => {
        expect(atLoad).toEqual(["const start = () => {", "if (!onlyInHome()) start();"]);
        expect(main).toMatch(/import \{[^}]*\bonlyInHome\b[^}]*\} from "@psibase\/common-lib";/);
    });
    it("the page has no sign-in of its own: it leaves for no sign-in page and asks whether it owns the tab nowhere", () => {
        expect(main).not.toMatch(/switchTo|signIn|ownsTab|onSignIn/);
    });
});
