// @vitest-environment node
// THE SCHEMA THE AUTH-DELG QUERY SERVICE PUBLISHES, MET BY THIS HOST'S COMPILER (pql.ts).
//
// The service's own test writes two files, and both are READ FROM THE TREE here, so a schema or a text
// that changes there is met here with no copy to forget:
//   packages/system/AuthDelegate/schema.bin                    what `GET /pql-schema` answers
//   packages/system/AuthDelegate/test/vectors/owner-pql.json   for each of the five texts sent to the
//       service: the request the text compiles to, and the whole answer of the service
//
// For each text: what this host POSTs is the file's request, byte for byte; what it hands back for the
// file's answer is the GraphQL answer the file's rule lines describe; and the two texts the host itself
// asks of that service (verifiers.ts: an app's owner, and the owners of its package's services) are the
// file's texts c and d.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { PQL } from "./door";
import { type Stamped, fromHex, toHex } from "./host";
import { GRAPHQL, type PqlDeps, createPql } from "./pql";
import { OWNER_AUTH, readVerifiers } from "./verifiers";

const HELD = resolve(import.meta.dirname, "../../../../../../packages/system/AuthDelegate");
type Case = { name: string; shape: string; accounts: string[]; query: string; request: string; answer: string };
const schema = new Uint8Array(readFileSync(resolve(HELD, "schema.bin")));
const { cases } = JSON.parse(readFileSync(resolve(HELD, "test/vectors/owner-pql.json"), "utf8")) as { cases: Case[] };
const SHAPES = ["a", "b", "c", "d", "e"];
const held = (shape: string) => cases.find((c) => c.shape === shape)!;

// The file's rule lines, as values: an account's owner and the auth service of that owner; null: it has no owner.
const SAID: Record<string, { owner: string; ownerAuth: string } | null> = {
    alice: { owner: "bob", ownerAuth: "auth-sig" },
    bob: null,
    carol: { owner: "alice", ownerAuth: "auth-delg" },
    nobody: null,
};
// Under which name each shape's text asks for its `n`th account's owner, and for the auth service of that owner.
const NAMED: Record<string, (n: number) => { owner: string; ownerAuth?: string }> = {
    a: () => ({ owner: "owner", ownerAuth: "ownerAuth" }),
    b: (n) => ({ owner: `o${n}`, ownerAuth: `a${n}` }),
    c: () => ({ owner: "owner" }),
    d: (n) => ({ owner: `a${n}` }),
    e: () => ({ owner: "owner" }),
};
/** The GraphQL answer to a case's text, by the rule lines: a field for each name asked, in the text's order. */
const answerOf = (c: Case) => {
    const data: Record<string, unknown> = {};
    c.accounts.forEach((account, n) => {
        const names = NAMED[c.shape](n);
        const said = SAID[account];
        data[names.owner] = said && { owner: said.owner };
        if (names.ownerAuth !== undefined) data[names.ownerAuth] = said && said.ownerAuth;
    });
    return JSON.stringify({ data });
};

/** The host's compiler over a node that publishes the held schema for every service, keeps what it is handed and answers `answer`. */
const host = (answer: string) => {
    const sent: { to: string; body: string }[] = [];
    const deps: PqlDeps = {
        schema: async () => schema,
        post: async (app, contentType, body): Promise<Stamped> => {
            sent.push({ to: `${app} ${contentType}`, body: toHex(body) });
            return { body: fromHex(answer), block: 61 };
        },
    };
    return { pql: createPql(deps), sent };
};

describe("the schema the auth-delg query service publishes, and this host's compiler", () => {
    it("the held file has the five texts, one of each shape", () => {
        expect(cases.map((c) => c.shape)).toEqual(SHAPES);
    });
    for (const shape of SHAPES)
        it(`text ${shape}: the request is the held one, byte for byte, and the held answer is read as the rule lines say`, async () => {
            const c = held(shape);
            const { pql, sent } = host(c.answer);
            const answer = await pql.post(OWNER_AUTH, GRAPHQL, new TextEncoder().encode(c.query), true);
            // One request, compiled, to the service's pql door: nothing as text, and nothing to `accounts` for a name.
            expect(sent.map((s) => s.to)).toEqual([`${OWNER_AUTH} ${PQL}`]);
            expect(sent.map((s) => s.body)).toEqual([c.request]);
            expect(new TextDecoder().decode(answer.body)).toBe(answerOf(c));
        });
});

describe("the texts this host asks the auth-delg query service itself", () => {
    const AUTH = JSON.stringify({ data: { getAccount: { authService: OWNER_AUTH } } });
    it("an app's owner: the held text c", async () => {
        const c = held("c");
        const asked: string[] = [];
        await readVerifiers(c.accounts[0], async (service, query) => (service === OWNER_AUTH ? void asked.push(query) : AUTH));
        expect(asked).toEqual([c.query]);
    });
    it("the owners of a package's services: the held text d, with the held names in the places of the services'", async () => {
        const d = held("d");
        // The host asks about the services ONE package installs beside the app: each once, in the order of
        // their names. The held text asks about four names over and over. So the package here installs as
        // many services as the held text has names, and the text the host makes is compared with the held
        // one after each service's name in it is swapped for the held name of the same place.
        const letters = "abcdefgh";
        const services = d.accounts.map((_, n) => `svc${letters[n >> 3]}${letters[n & 7]}`);
        const installed = { edges: [{ node: { owner: "root", accounts: ["shop", ...services], services: ["shop", ...services] } }], pageInfo: { hasNextPage: false } };
        const asked: string[] = [];
        await readVerifiers("shop", async (service, query) => {
            if (service === "packages") return JSON.stringify({ data: { installed } });
            if (service !== OWNER_AUTH) return AUTH;
            // (The app's own owner first; the text after it is the one of the services, and nothing more is needed.)
            return asked.push(query) === 1 ? JSON.stringify({ data: { owner: { owner: "root" } } }) : undefined;
        });
        const made = services.reduce((text, service, n) => text.replace(`"${service}"`, `"${d.accounts[n]}"`), asked[1]);
        expect(made).toBe(d.query);
    });
});
