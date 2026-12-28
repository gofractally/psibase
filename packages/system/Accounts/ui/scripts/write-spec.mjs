// Writes ../SPEC.md from the one table (src/spec-status.ts). `yarn mock` runs it first.
// (Node 22 runs the table's TypeScript as it is: it has types only.)
//
// With --check it writes nothing. It says, naming the item, where SPEC.md is
// not the table written out, where a file the table cites is not in the tree,
// and where a name the table cites is not in its file; then it ends with
// status 1. It reads the cited files, of this package and of others, as TEXT
// and for a name's presence only: it holds no behaviour, of this page or of
// anything else, and it is no test. No test runs it and the suite does not:
// whoever changes the table runs it.
//   node --no-warnings scripts/write-spec.mjs --check
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { SPEC, specMarkdown } from "../src/spec-status.ts";

const here = path.dirname(fileURLToPath(import.meta.url));
const to = path.resolve(here, "../SPEC.md");
/** The repository's root: the cited files are named from it. */
const root = path.resolve(here, "../../../../..");

/**
 * Whether `name` stands in `text` as a whole: where it begins or ends with a letter, a digit or `_`, the character
 * beside it there is none of those. So `fn app` is not found in `fn apps`, nor `NAME AuthSig` in `NAME AuthSigner`.
 */
const holds = (text, name) => {
    const inWord = (letter) => /[A-Za-z0-9_]/.test(letter ?? "");
    for (let from = text.indexOf(name); from !== -1; from = text.indexOf(name, from + 1)) {
        const joinedBefore = inWord(name[0]) && inWord(text[from - 1]);
        const joinedAfter = inWord(name.at(-1)) && inWord(text[from + name.length]);
        if (!joinedBefore && !joinedAfter) return true;
    }
    return false;
};

/** Where SPEC.md is not the table written out: a line each, naming the item whose line it is. */
const pageFaults = () => {
    if (!fs.existsSync(to)) return ["SPEC.md: not there"];
    const want = specMarkdown().split("\n");
    const have = fs.readFileSync(to, "utf8").split("\n");
    // The item a line of the table written out is the line OF: in the build list the line ends with the item's name,
    // in the table the name ends the first cell and the class follows it. (What an item needs may hold a name in
    // brackets of its own, as an address in code type: that is not the item's.)
    const ids = new Set(SPEC.map((row) => row.id));
    const name = "\\(`([^`]+)`(?:, requirement of `[^`]+`)?\\)";
    const named = (text = "") => {
        const id = (new RegExp(`^- .* ${name}$`).exec(text) ?? new RegExp(`^\\| .*? ${name} \\| [abch]: `).exec(text))?.[1];
        return ids.has(id) ? id : undefined;
    };
    // The item of a line: the one whose line it is, or for the line under it in the build list (what the item needs)
    // the one above. Any other line (the head, a heading) is no item's.
    const itemOf = (line) => named(want[line]) ?? (want[line]?.startsWith("  - ") ? named(want[line - 1]) : undefined) ?? "no item";
    const around = (text, at) => JSON.stringify((text ?? "").slice(Math.max(0, at - 30), at + 30));
    const faults = [];
    const differs = (line) => {
        const [a, b] = [want[line] ?? "", have[line] ?? ""];
        let at = 0;
        while (at < a.length && a[at] === b[at]) at++;
        faults.push(`${itemOf(line)}: SPEC.md, line ${line + 1}, is not the table written out: the table has ${around(a, at)}, SPEC.md has ${around(b, at)}`);
    };
    if (want.length !== have.length) {
        // Lines were added or taken out: every line after the first one that differs would differ too.
        const first = want.findIndex((line, at) => line !== have[at]);
        differs(first === -1 ? want.length : first);
        faults.push(`SPEC.md has ${have.length} lines, the table written out has ${want.length}`);
    } else want.forEach((line, at) => line !== have[at] && differs(at));
    return faults;
};

/** Where a cited file is not in the tree, or a cited name is not in its file: a line each, naming the item. */
const citeFaults = () => {
    const faults = [];
    const texts = new Map();
    const count = { cites: 0, files: 0, names: 0 };
    for (const row of SPEC)
        for (const cite of row.evidence) {
            count.cites++;
            if (!cite.file) {
                if (cite.names.length) faults.push(`${row.id}: names with no file: ${cite.names.join(", ")}`);
                continue;
            }
            const at = path.resolve(root, cite.file);
            if (path.relative(root, at).startsWith("..") || !fs.existsSync(at)) {
                faults.push(`${row.id}: cites ${cite.file}, which is not in the tree`);
                continue;
            }
            count.files++;
            if (!cite.names.length) continue;
            if (fs.statSync(at).isDirectory()) {
                faults.push(`${row.id}: cites names in ${cite.file}, which is a folder`);
                continue;
            }
            if (!texts.has(at)) texts.set(at, fs.readFileSync(at, "utf8"));
            for (const name of cite.names) {
                if (holds(texts.get(at), name)) count.names++;
                else faults.push(`${row.id}: \`${name}\` is not in ${cite.file}`);
            }
        }
    return { faults, count };
};

const args = process.argv.slice(2);
if (!args.length) {
    fs.writeFileSync(to, specMarkdown());
    console.log(`wrote ${to}`);
} else if (args.length === 1 && args[0] === "--check") {
    const { faults: cited, count } = citeFaults();
    const faults = [...pageFaults(), ...cited];
    for (const fault of faults) console.error(fault);
    if (faults.length) {
        console.error(`${faults.length} to put right; nothing was written`);
        process.exitCode = 1;
    } else console.log(`SPEC.md is the table written out. ${SPEC.length} items, ${count.cites} entries of evidence: the ${count.files} that cite a file or a folder find it in the tree, and their ${count.names} names are each in its file.`);
} else {
    console.error("usage: node --no-warnings scripts/write-spec.mjs [--check]\nNothing was written.");
    process.exitCode = 2;
}
