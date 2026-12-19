import { ACCOUNT } from "./words";
// A request's link: what the person who made a request gives the other
// person. It opens Favor on "Record a favor @x showed you", filled in.
// THE SECRET IS IN THE ADDRESS'S FRAGMENT, which a browser sends to no
// server.

export type Asked = { from: string; symbol: string; amount: string; secret: string };

const MARK = "#record?";

/** The link for a request of `from`'s, at Favor's address `origin`. */
export const requestLink = (origin: string, asked: Asked): string => {
    const said = new URLSearchParams({ from: asked.from, symbol: asked.symbol });
    if (asked.amount && asked.amount !== "0") said.set("amount", asked.amount);
    said.set("request", asked.secret);
    const url = new URL(origin);
    url.pathname = "/";
    url.search = "";
    url.hash = `${MARK.slice(1)}${said}`;
    return url.toString();
};

/** What a link's fragment asks, if it is a request's link and well formed; else null. Nothing in it is trusted further than a form's first filling. */
export const readRequestLink = (hash: string): Asked | null => {
    if (!hash.startsWith(MARK)) return null;
    const said = new URLSearchParams(hash.slice(MARK.length));
    const asked = { from: said.get("from") ?? "", symbol: said.get("symbol") ?? "", amount: said.get("amount") ?? "", secret: said.get("request") ?? "" };
    if (!ACCOUNT.test(asked.from)) return null;
    if (!/^[A-Z]{2,12}$/.test(asked.symbol)) return null;
    if (asked.amount && !/^\d+(\.\d{1,8})?$/.test(asked.amount)) return null;
    if (asked.secret && !/^[0-9a-f]{64}$/.test(asked.secret)) return null;
    return asked;
};
