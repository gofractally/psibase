// THE PERSON SIGNS OUT in the dock (the account's menu): the role they were in goes with them.
// Read in the sources (the dock's page is not loaded in a test): every `*.ts` and `*.tsx` under `src/`, in whatever
// folder, the tests apart. So the rule is held wherever the dock's sign-out is written, and of every place that signs out.
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const src = dirname(fileURLToPath(import.meta.url));
/** Home's sources, each by its path under `src/`. */
const sources = (readdirSync(src, { recursive: true }) as string[])
    .filter((file) => /\.tsx?$/.test(file) && !/\.test\.tsx?$/.test(file))
    .sort()
    .map((file) => ({ file, text: readFileSync(join(src, file), "utf8") }));
/** The sources in which `what` is found, once for each place it is found. */
const places = (what: RegExp) => sources.flatMap(({ file, text }) => (text.match(new RegExp(what.source, "g")) ?? []).map(() => file));

describe("Home's Sign out", () => {
    it("forgets the role kept for this tab BEFORE the account is signed out: the next log-in starts as the person", () => {
        // EVERY place a source of Home's signs the account out is one that forgot the kept role first.
        const signsOut = places(/\.signOut\(/);
        expect(signsOut).not.toEqual([]);
        expect(places(/case "sign-out":\s*(?:(?:\/\/[^\n]*|forgetFragment\(tabKeeper\(\)\);)\n\s*)*forgetKeptRole\(\);\s*return void account\.signOut\(\);/)).toEqual(signsOut);
        const holds = sources.find(({ text }) => text.includes("const forgetKeptRole = () => {"))?.text ?? "";
        const forget = holds.slice(holds.indexOf("const forgetKeptRole = () => {"), holds.indexOf("const keepRole = () => {"));
        // (Through the dock's door for this tab, where the stack is kept by network: by-network.ts.)
        expect(forget).toMatch(/if \(who\) kept\.tab\.removeItem\(ROLE_KEY\(who\)\);/);
    });

    it("a role's stack is taken up at the start only from what is kept under the signed-in account's own name", () => {
        // EVERY place a source of Home's takes the stack up at the start takes it from there.
        const takenUp = places(/rolePath = stackOnStart\(/);
        expect(takenUp).not.toEqual([]);
        expect(places(/rolePath = stackOnStart\(knownWho\(true, account_\), \(account\) => kept\.tab\.getItem\(ROLE_KEY\(account\)\)\);/)).toEqual(takenUp);
    });
});
