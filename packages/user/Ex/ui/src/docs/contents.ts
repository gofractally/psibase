// THE DOCS' CONTENTS: every page of the docs, in reading order. `name` is the page's name in its address
// (`#doc=<name>`, lib/place.ts); `title` and `line` are what the contents list and the landing page's doors say of it.
export type DocName = "money" | "moves";
export type DocEntry = { name: DocName; title: string; line: string };

export const DOCS: DocEntry[] = [
    { name: "money", title: "Where your money is", line: "Wallet, spot, margin, an open order, the pool: whose it is and who can move it." },
    { name: "moves", title: "How money moves", line: "A transfer, a trade, a margin order: every step your funds take." },
];
export const docNamed = (name: string | null): DocEntry | null => DOCS.find((d) => d.name === name) ?? null;
/** The page after this one in reading order; null: it is the last. */
export const nextDoc = (name: DocName): DocEntry | null => DOCS[DOCS.findIndex((d) => d.name === name) + 1] ?? null;
