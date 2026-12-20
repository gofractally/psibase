// psi's terms (../../terms/psi.md, bond.md) drawn as elements. The files are
// written in four forms and no other, and those are all that is read here: a
// heading (`#`, `##`, `###`), a paragraph on one line, a point (`- `) and
// `**bold**`. Every word is set as text; nothing of a file is parsed as
// markup. (The query service says the same files plainly, for the token's own
// terms page: ../../query-service/src/terms.rs.)
import { type Child, h } from "./dom";

/** A line's words: those between `**` and `**` stand out. */
const words = (line: string): Child[] => line.split("**").map((part, i) => (i % 2 ? h("strong", {}, part) : part));

/** The headings of a document shown inside a section: its title is the section's second heading. */
const HEADINGS = ["h2", "h3", "h4"] as const;

export const markdown = (source: string): Child[] => {
    const out: Child[] = [];
    let points: Child[] = [];
    const endPoints = () => {
        if (points.length) out.push(h("ul", {}, points));
        points = [];
    };
    for (const raw of source.split("\n")) {
        const line = raw.trimEnd();
        if (line.startsWith("- ")) {
            points.push(h("li", {}, words(line.slice(2))));
            continue;
        }
        endPoints();
        const heading = /^(#{1,3}) (.+)$/.exec(line);
        if (heading) out.push(h(HEADINGS[heading[1].length - 1], {}, words(heading[2])));
        else if (line !== "") out.push(h("p", {}, words(line)));
    }
    endPoints();
    return out;
};
