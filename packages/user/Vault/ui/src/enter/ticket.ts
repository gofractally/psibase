// A request by the vault's frame under an app's pages that the vault's own
// page acts on (show a phrase, take one in, destroy an erasable sub-seed),
// where the two do not share storage (gofractally/psibase#2334, section 3).
//
// Where they share it, the frame writes a ticket into the vault's storage
// and the page is given its id (store.ts). Where they do not, the request
// travels as the ARGUMENTS of the visit to the page, through the app's own
// hands, with a checksum under the PARTITION SECRET: 32 bytes the vault's
// page put in that app's grant and kept (enter/page.ts). An app can neither
// make such a request nor change one; one made for another account or
// another app does not check; and it is good for five minutes.
//
//   ticket = "p1." base64url(JSON) "." base64url(HMAC-SHA-256(partition secret, "psibase/vault/ticket/v1\n" || JSON))
import { fromB64Url, toB64Url } from "./transport";

export interface Asked {
    kind: "export" | "import" | "destroy";
    account: string;
    service: string;
    seed: string;
}
interface Carried extends Asked {
    until: number;
    nonce: string;
}

const GOOD_FOR_MS = 5 * 60 * 1000;
const text = new TextEncoder();
const mac = async (secret: Uint8Array, body: Uint8Array) => {
    const key = await crypto.subtle.importKey("raw", secret as BufferSource, { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
    const label = text.encode("psibase/vault/ticket/v1\n");
    const data = new Uint8Array(label.length + body.length);
    data.set(label);
    data.set(body, label.length);
    return new Uint8Array(await crypto.subtle.sign("HMAC", key, data));
};

export const isSigned = (ticket: string) => ticket.startsWith("p1.");

export const signedTicket = async (partitionSecret: Uint8Array, asked: Asked, now = Date.now()): Promise<string> => {
    const carried: Carried = { ...asked, until: now + GOOD_FOR_MS, nonce: toB64Url(crypto.getRandomValues(new Uint8Array(12))) };
    const body = text.encode(JSON.stringify(carried));
    return `p1.${toB64Url(body)}.${toB64Url(await mac(partitionSecret, body))}`;
};

/** What a signed ticket asks, without checking it: to know whose partition secret checks it. */
export const peek = (ticket: string): Asked | undefined => {
    try {
        const [mark, body, sum] = ticket.split(".");
        if (mark !== "p1" || !body || !sum) return undefined;
        const c = JSON.parse(new TextDecoder().decode(fromB64Url(body))) as Partial<Carried>;
        if (
            (c.kind !== "export" && c.kind !== "import" && c.kind !== "destroy") ||
            typeof c.account !== "string" ||
            typeof c.service !== "string" ||
            typeof c.seed !== "string" ||
            typeof c.until !== "number"
        )
            return undefined;
        return { kind: c.kind, account: c.account, service: c.service, seed: c.seed };
    } catch {
        return undefined;
    }
};

/** What a signed ticket asks, if it checks under `partitionSecret` and is not past its time; nothing otherwise. */
export const checked = async (partitionSecret: Uint8Array, ticket: string, now = Date.now()): Promise<Asked | undefined> => {
    try {
        const [mark, body, sum] = ticket.split(".");
        if (mark !== "p1" || !body || !sum) return undefined;
        const bytes = fromB64Url(body);
        const want = await mac(partitionSecret, bytes);
        const got = fromB64Url(sum);
        // ONE REQUEST HAS ONE TEXT: the text its maker writes (`signedTicket`). A ticket passes through an app's
        // hands, and it is known by its text where it is kept or compared (page.ts, go-mark.ts). The last character
        // of a base64url text can carry bits of no byte, which the decoding drops unasked: several texts decode to
        // the bytes that check, and only the maker's is taken.
        if (toB64Url(bytes) !== body || toB64Url(got) !== sum) return undefined;
        if (got.length !== want.length) return undefined;
        let differ = 0;
        for (let i = 0; i < want.length; ++i) differ |= want[i] ^ got[i];
        if (differ !== 0) return undefined;
        const c = JSON.parse(new TextDecoder().decode(bytes)) as Carried;
        if (!(now < c.until)) return undefined;
        return peek(ticket);
    } catch {
        return undefined;
    }
};
