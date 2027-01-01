// @vitest-environment node
// THE SCHEMA THE BRANDING SERVICE PUBLISHES, MET BY THIS HOST'S COMPILER (pql.ts).
//
// The service answers prepared queries only, and its own test writes two files. Both are READ FROM THE
// TREE here when the test runs, so a schema or a text that changes there is met here with no copy to
// forget, and no byte of either is written in this file:
//   packages/user/Branding/schema.bin                               what `GET /pql-schema` answers
//   packages/user/Branding/service/tests/vectors/branding-pql.json  for each text the tree sends to the
//       service: the request the text compiles to, and the service's whole answer on a chain where
//       nothing was ever set (`unset`) and on the same chain after a name, a logo and a profile were (`set`)
//
// For each text that has a request, on both answers: what this host POSTs is the held request, byte for
// byte, to the service's pql door, and what it hands back for the held answer is the held JSON. The text
// that asks about the schema is answered here, from the schema, and the service is asked nothing. A text
// the schema does not have is handed on as text. And the one text the host asks that service itself
// (host.ts: the network's name) is the file's first.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { channelOf } from "../test/named";
import { PQL } from "./door";
import { ClientHost, type HostDeps, type Stamped, fromHex, toHex } from "./host";
import { GRAPHQL, type PqlDeps, createPql } from "./pql";
import { refusedQuery } from "./refused-query";

const HELD = resolve(import.meta.dirname, "../../../../../../packages/user/Branding");
/** One answer of a case: the whole GraphQL answer, and the whole answer of the pql door in hex lines (null: the service is asked nothing). */
type Side = { json: unknown; answer: string[] | null };
/** A text (`as` is the content type it is posted with in the tree) and the request it compiles to, in hex lines (null: it asks about the schema). */
type Case = { shape: string; query: string; as: string; request: string[] | null; unset: Side; set: Side };
const schema = new Uint8Array(readFileSync(resolve(HELD, "schema.bin")));
const { cases, refused } = JSON.parse(readFileSync(resolve(HELD, "service/tests/vectors/branding-pql.json"), "utf8")) as { cases: Case[]; refused: { query: string }[] };
const STATES = ["unset", "set"] as const;
const BRANDING = "branding";
const bytes = (text: string) => new TextEncoder().encode(text);
const text = (body: Uint8Array) => new TextDecoder().decode(body);

/** The host's compiler over a node that publishes the held schema, keeps what it is handed and answers a door (by its content type) as `answers` does. */
const host = (answers: (contentType: string) => Uint8Array) => {
    const sent: { to: string; body: string }[] = [];
    const deps: PqlDeps = {
        schema: async () => schema,
        post: async (app, contentType, body): Promise<Stamped> => {
            sent.push({ to: `${app} ${contentType}`, body: toHex(body) });
            return { body: answers(contentType), block: 61 };
        },
    };
    return { pql: createPql(deps), sent };
};
/** The node of one held answer: its pql door answers the held bytes, and its text door the held JSON, which is that door's whole answer to the text. */
const node = (side: Side) => (contentType: string) => (contentType === PQL ? fromHex((side.answer ?? []).join("")) : bytes(JSON.stringify(side.json)));

// EVERY TEXT GOES THE ONE ROAD THIS HOST HAS, as GraphQL text, whatever the case's `as` says: the host
// compiles text, and a body of any other content type (an object with the text in `query`, say) is carried
// as it is. The held JSON is compared as a VALUE: the file holds it as an object, and the order of an
// object's members is nothing the file promises.
describe("the schema the branding service publishes, and this host's compiler", () => {
    for (const c of cases)
        for (const state of STATES) {
            const { request } = c;
            const { json } = c[state];
            if (request !== null)
                it(`${state}, "${c.query}" as ${c.as} (${c.shape}): the request is the held one, byte for byte, and the held answer is read as the held JSON`, async () => {
                    const { pql, sent } = host(node(c[state]));
                    const handed = await pql.post(BRANDING, GRAPHQL, bytes(c.query), true);
                    expect(sent.map((s) => s.to)).toEqual([`${BRANDING} ${PQL}`]);
                    expect(sent.map((s) => s.body)).toEqual([request.join("")]);
                    expect(JSON.parse(text(handed.body))).toEqual(json);
                });
            else
                it(`${state}, "${c.query}" as ${c.as} (${c.shape}): answered here from the schema, and the service is asked nothing`, async () => {
                    const { pql, sent } = host(node(c[state]));
                    // (What was sent is looked at first, whatever became of the answer: a request has no held answer here.)
                    const handed = await pql.post(BRANDING, GRAPHQL, bytes(c.query), true).catch(() => undefined);
                    expect(sent).toEqual([]);
                    expect(handed && JSON.parse(text(handed.body))).toEqual(json);
                });
        }
});

// A refusal's status is the node's, and so are its words: neither is this host's. What this host does
// with such a text is held: it sends nothing compiled; the text goes to the text door, and only where the
// node has none does the host answer, as a refusal is told in the file's rule lines (by `errors`).
describe("a text the branding service's schema does not have", () => {
    for (const r of refused) {
        it(`"${r.query}": is handed as text to the service's text door, and that door's answer is handed back as it is`, async () => {
            const said = JSON.stringify({ errors: [{ message: "what the text door says of it" }] });
            const { pql, sent } = host(() => bytes(said));
            const handed = await pql.post(BRANDING, GRAPHQL, bytes(r.query), true);
            expect(sent).toEqual([{ to: `${BRANDING} ${GRAPHQL}`, body: toHex(bytes(r.query)) }]);
            expect(text(handed.body)).toBe(said);
        });
        it(`"${r.query}": where the node has no text door, the refusal is this host's own: errors that are not empty, and no data`, async () => {
            const { pql } = host(() => {
                // (As deps.ts tells a path the node does not have.)
                throw new Error(refusedQuery(404, ""));
            });
            const answer = JSON.parse(text((await pql.post(BRANDING, GRAPHQL, bytes(r.query), true)).body));
            expect({ errors: Array.isArray(answer.errors) && answer.errors.length > 0, data: answer.data ?? null }).toEqual({ errors: true, data: null });
        });
    }
});

describe("the text this host asks the branding service itself", () => {
    it("the network's name: the held text of the file's first case, asked by the host's own function", async () => {
        // (The file's first case is this host's own question: its `shape` says so.)
        const first = cases[0];
        const asked: string[] = [];
        const stamped: HostDeps["stamped"] = async (app, contentType, body) => {
            asked.push(`${app} ${contentType} ${text(body)}`);
            return { body: bytes(JSON.stringify(first.unset.json)), block: 61 };
        };
        const own = new ClientHost({ stamped } as unknown as HostDeps);
        await new Promise<void>((told) => own.networkName(channelOf({ app: "tokens", send: () => told() }), 1));
        expect(asked).toEqual([`${BRANDING} ${GRAPHQL} ${first.query}`]);
    });
});
