// WHETHER VISITORS MUST SIGN IN: the node's identity gate, as the admin
// pages read and set it (x-http on this node: GET/PUT /identity_gate,
// `{"required": bool}`; packages/local/XHttp).
//
// While it is on, somebody who is signed in to nothing is answered nothing
// by the chain's apps: a browser is sent to the sign-in page, a request is
// refused. Signing up and signing in are open either way. It is this
// node's own rule (another node of the same network has its own), and it
// is kept across restarts. A node on which no admin has set it has it on
// (a test node, off): a network made or joined from these pages asks
// visitors to sign in with nothing done here.
//
// It is asked of x-http's host, as every other setting of a node service
// is: with the admin's token, through `adminFetch`
// (src/lib/admin-requests.ts). The admin's session is enough to change it.
// It is not a touch of the passkey: a touch is proven to the node's vault,
// which takes one only for what is done to the vault itself
// (rust/node/psinode/VAULT.md, section 6).
//
// Nothing here reads `window`: the page gives its `adminFetch` and the
// address, a test gives its own (test/visitor-gate.test.mjs).

type Fetch = (address: string, init?: RequestInit & { headers?: Record<string, string> }) => Promise<Response>;

const refusal = async (reply: Response, doing: string): Promise<Error> => {
    const text = (await reply.text().catch(() => "")).trim();
    const said = text && text.length < 200 && !text.includes("<") ? `: ${text}` : "";
    return new Error(`The node refused ${doing} (${reply.status})${said}`);
};

/** The node's answer, or nothing if it is not one: only `{"required": true|false}` is. */
export const parseGate = (body: unknown): boolean | undefined => {
    const required =
        typeof body === "object" && body !== null && !Array.isArray(body)
            ? (body as { required?: unknown }).required
            : undefined;
    return typeof required === "boolean" ? required : undefined;
};

/** `address`: x-http's `/identity_gate` on this node. */
export const visitorGate = (ask: Fetch, address: string) => {
    /** Whether visitors must sign in, as the node says it now. */
    const required = async (): Promise<boolean> => {
        const reply = await ask(address, {
            method: "GET",
            cache: "no-store",
            headers: { Accept: "application/json" },
        });
        if (!reply.ok) throw await refusal(reply, "to say whether visitors must sign in");
        const said = parseGate(await reply.json().catch(() => undefined));
        // (Not taken for "off": a page that shows an open network as it
        // would a network that never answered tells the operator nothing.)
        if (said === undefined)
            throw new Error("The node's answer about whether visitors must sign in is not one.");
        return said;
    };
    return {
        required,
        /** Sets it, and answers what the node says it is afterwards: the page shows that and not what it asked for. */
        set: async (on: boolean): Promise<boolean> => {
            const reply = await ask(address, {
                method: "PUT",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ required: on }),
            });
            if (!reply.ok) throw await refusal(reply, "the change");
            const now = await required();
            if (now !== on)
                throw new Error(
                    `The node took the change and still says that visitors ${now ? "must sign in" : "need not sign in"}.`,
                );
            return now;
        },
    };
};

export type VisitorGate = ReturnType<typeof visitorGate>;
