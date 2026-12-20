// @vitest-environment node
// EVERY PUSH OF THIS ORIGIN IS WRITTEN DOWN (signed-log.ts): no file posts to `/push_transaction` without the log's
// two calls. A new place that sends a transaction fails here until it notes it.
import { readFileSync, readdirSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

describe("no file of this origin posts a transaction without the log", () => {
    const src = fileURLToPath(new URL("..", import.meta.url));
    const files = (dir: string): string[] =>
        readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? files(join(dir, e.name)) : /\.tsx?$/.test(e.name) && !/\.test\.tsx?$/.test(e.name) ? [join(dir, e.name)] : []));
    /** Files that name the address and send nothing to it: the two doors that only LOOK at a request. */
    const ONLY_READ = new Set(["supervisor.ts", "plugin/errors.ts"]);
    const naming = files(src)
        .map((path) => ({ name: relative(src, path), text: readFileSync(path, "utf8") }))
        // (In code, not in a comment's prose: the address inside a string.)
        .filter(({ text }) => /["'`/]push_transaction/.test(text.replace(/^\s*(\/\/|\*|\/\*).*$/gm, "")));

    it("the files that name `/push_transaction` are the five that send and the two that only look", () => {
        expect(naming.map((f) => f.name).sort()).toEqual(
            ["host/publish-roots-doors.ts", "plugin/errors.ts", "plugin/plugin-host.ts", "sign-in/context.ts", "sign-in/owner-tx.ts", "supervisor.ts"].sort(),
        );
    });
    it("each one that sends notes the push before it and the answer after it", () => {
        for (const { name, text } of naming) {
            if (ONLY_READ.has(name)) continue;
            expect(text, name).toMatch(/import \{[^}]*noteSending[^}]*\} from "(\.\.\/host|\.)\/signed-log";/);
            const sending = text.match(/noteSending\(/g)?.length ?? 0;
            const answered = text.match(/note(Answered|Response)\(/g)?.length ?? 0;
            expect(sending, `${name}: noteSending`).toBeGreaterThan(0);
            expect(answered, `${name}: the answer`).toBe(sending);
        }
        // (plugin-host.ts has two: a plugin's request, and the one action sent in a role.)
        expect(naming.find((f) => f.name === "plugin/plugin-host.ts")!.text.match(/noteSending\(/g)).toHaveLength(2);
    });
});
