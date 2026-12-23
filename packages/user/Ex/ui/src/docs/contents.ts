// THE DOCS' CONTENTS: every page of the docs, in reading order. `name` is the page's name in its address
// (`#doc=<name>`, lib/place.ts); `title` and `line` are what the contents list and the landing page's doors say of it.
// A page is listed here when it is written: nothing leads to a page that is not there.
export type DocName = "money" | "moves" | "pool" | "margin" | "interest" | "lending" | "shares" | "fees" | "stops" | "issuer" | "shown";
export type DocEntry = { name: DocName; title: string; line: string };

export const DOCS: DocEntry[] = [
    { name: "money", title: "Where your money is", line: "Wallet, spot, an open order, the pool, margin: where it sits and who can take it out." },
    { name: "moves", title: "How money moves", line: "In and out, a trade with the pool, orders that share a fill, an order on a loan." },
    { name: "pool", title: "The pool and the order book", line: "Who fills an order and at what price: the pool and resting orders in turn, the prices orders rest at." },
    { name: "shares", title: "Pool shares", line: "What a share is and earns, entering with one token or both, what it risks against holding, leaving." },
    { name: "fees", title: "Fees", line: "The one fee of a trade: who pays it and who is paid, how much, in which token; what costs nothing." },
    { name: "margin", title: "Margin, and when it is called", line: "What you owe and hold, the 1.25x rule, when a part is sold and how much." },
    { name: "interest", title: "How interest is calculated", line: "The rate, what moves it, what a loan costs by the hour and the day, who is paid." },
];
export const docNamed = (name: string | null): DocEntry | null => DOCS.find((d) => d.name === name) ?? null;
