// What the page reads: the escrow's query service, through the escrow's
// own plugin (which carries the signed-in account's session), checked
// with zod before anything is drawn from it.
import { z } from "zod";

import { graphqlAuth } from "@shared/lib/graphql/graphql-auth";

import { escrow } from "./plugin";

const zToken = z.object({
    precision: z.number(),
    label: z.string(),
    cancelled: z.boolean(),
    issuerRun: z.boolean(),
});

const zTicket = z.object({
    id: z.string(),
    open: z.boolean(),
    tokenId: z.number(),
    buyer: z.string(),
    seller: z.string(),
    agent: z.string(),
    expires: z.number(),
    roles: z.string().array(),
    full: z.boolean(),
    seed: z.number().nullable(),
    window: z.number().nullable(),
    releasedAt: z.number().nullable(),
    disputed: z.boolean().nullable(),
    proposer: z.string().nullable(),
    proposalToSeller: z.string().nullable(),
    proposalToBuyer: z.string().nullable(),
    held: z.string().nullable(),
    releasedToSeller: z.string().nullable(),
    releasedToBuyer: z.string().nullable(),
    heldTerms: z.number().nullable(),
    token: zToken.nullable(),
});

const TICKET = `id open tokenId buyer seller agent expires roles full seed window releasedAt disputed proposer proposalToSeller proposalToBuyer held releasedToSeller releasedToBuyer heldTerms token { precision label cancelled issuerRun }`;

const zAgent = z.object({ account: z.string(), description: z.string() });
export type Agent = z.infer<typeof zAgent>;

const zPlace = z.object({
    trustee: z.string(),
    beneficiary: z.string(),
    kind: z.number(),
});

const zLine = z.object({
    rowid: z.string(),
    step: z.number().nullable(),
    stepName: z.string().nullable(),
    by: z.string(),
    moved: z.boolean(),
    amount: z.string().nullable(),
    from: zPlace.nullable(),
    to: zPlace.nullable(),
    heldAfter: z.string().nullable(),
    memo: z.string(),
    data: z.string(),
    closed: z.boolean(),
    disputed: z.boolean(),
    proposer: z.string().nullable(),
    proposalToSeller: z.string().nullable(),
    proposalToBuyer: z.string().nullable(),
});
export type Line = z.infer<typeof zLine>;

const zWaiting = z.object({
    tokenId: z.number(),
    ticket: z.string(),
    amount: z.string(),
});
export type Waiting = z.infer<typeof zWaiting>;

const ask = <T>(query: string) => graphqlAuth<T>(escrow.authorized.graphql, query);

/** A name or a ticket's number as a GraphQL string: only what an account name or a number is made of. */
const quoted = (text: string): string => {
    if (!/^[a-z0-9-]*$/.test(text)) throw new Error("not a name or a number");
    return `"${text}"`;
};

/** The registered agents: the first 50. */
export const getAgents = async () =>
    z
        .object({
            agents: z.object({
                edges: z.object({ node: zAgent }).array(),
                pageInfo: z.object({ hasNextPage: z.boolean() }),
            }),
        })
        .parse(
            await ask(
                `query { agents(first: 50) { edges { node { account description } } pageInfo { hasNextPage } } }`,
            ),
        ).agents;

/** The open tickets `user` is a party or the agent of: the first 50. */
export const getTickets = async (user: string) =>
    z
        .object({
            tickets: z.object({
                edges: z.object({ node: zTicket }).array(),
                pageInfo: z.object({ hasNextPage: z.boolean() }),
            }),
        })
        .parse(
            await ask(
                `query { tickets(user: ${quoted(user)}, first: 50) { edges { node { ${TICKET} } } pageInfo { hasNextPage } } }`,
            ),
        ).tickets;

/**
 * The open tickets `user` created under `seed`, newest first: how the
 * page finds the ticket it just opened, whose number the escrow made.
 */
export const getOpened = async (user: string, seed: number) =>
    z
        .object({ opened: zTicket.array() })
        .parse(
            await ask(
                `query { opened(user: ${quoted(user)}, seed: ${Math.trunc(seed) >>> 0}) { ${TICKET} } }`,
            ),
        ).opened;

/** What the escrow holds released for `user`, of tickets open or over. */
export const getWaiting = async (user: string) =>
    z
        .object({
            waiting: z.object({ rows: zWaiting.array(), more: z.boolean() }),
        })
        .parse(
            await ask(
                `query { waiting(user: ${quoted(user)}) { rows { tokenId ticket amount } more } }`,
            ),
        ).waiting;

/**
 * One ticket and its history, as whoever is signed in reads them: null
 * where it is not theirs to read (which is also the answer for a number
 * no ticket ever had); `history` null for the agent before a dispute.
 */
export const getTicket = async (id: string) =>
    z
        .object({
            ticket: zTicket.nullable(),
            history: z
                .object({
                    edges: z.object({ node: zLine }).array(),
                    pageInfo: z.object({ hasNextPage: z.boolean() }),
                })
                .nullable(),
        })
        .parse(
            await ask(
                `query { ticket(id: ${quoted(id)}) { ${TICKET} } history(ticket: ${quoted(id)}, first: 50) { edges { node { rowid step stepName by moved amount from { trustee beneficiary kind } to { trustee beneficiary kind } heldAfter memo data closed disputed proposer proposalToSeller proposalToBuyer } } pageInfo { hasNextPage } } }`,
            ),
        );

/** What is public of a token; null if there is none. */
export const getToken = async (id: number) =>
    z
        .object({ token: zToken.nullable() })
        .parse(
            await ask(
                `query { token(id: ${Math.trunc(id)}) { precision label cancelled issuerRun } }`,
            ),
        ).token;

/** The query a live subscription runs: small, and the same for anybody. */
export const LIVE_QUERY = `query { agents(first: 1) { pageInfo { hasNextPage } } }`;

/** The block the node's answers are read at now. */
export const getHeadBlock = async () =>
    z.object({ headBlock: z.number() }).parse(await ask(`query { headBlock }`))
        .headBlock;
