import { ACCOUNT } from "./words";
// A request's link: what the person who made a request gives the other
// person. It opens Favor on "Record a favor @x showed you", filled in.
// THE SECRET IS IN THE ADDRESS'S FRAGMENT, which a browser sends to no
// server.
//
// The link says the unit by its code and the amount in whole steps of it,
// as the plugin has them (`unit=1002&amount=50000` is 5 PSI): a link is
// read before anything is asked of the plugin, and needs no unit's places
// to be understood. No amount: any amount.

export type Asked = { from: string; unit: number; amount: bigint; secret: string };

const MARK = "#record?";

/** The link for a request of `from`'s, at Favor's address `origin`. */
export const requestLink = (origin: string, asked: Asked): string => {
    const said = new URLSearchParams({ from: asked.from, unit: String(asked.unit) });
    if (asked.amount) said.set("amount", asked.amount.toString());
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
    const [from, unit, amount, secret] = [said.get("from") ?? "", said.get("unit") ?? "", said.get("amount") ?? "0", said.get("request") ?? ""];
    if (!ACCOUNT.test(from)) return null;
    // A unit's code is a number below 65536; an amount a whole number of at most 16 digits (the form says what is too much).
    if (!/^(0|[1-9]\d{0,4})$/.test(unit) || Number(unit) > 65535) return null;
    if (!/^(0|[1-9]\d{0,15})$/.test(amount)) return null;
    if (secret && !/^[0-9a-fA-F]{64}$/.test(secret)) return null;
    return { from, unit: Number(unit), amount: BigInt(amount), secret: secret.toLowerCase() };
};
