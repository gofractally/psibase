// THE READ GRANT (`../../../APP-READ-GRANT.md`), as the wallet's page lists
// it: the apps the user was asked about reading, on this device, their
// balances, what waits for them to accept, and which tokens they have
// accepted or rejected, and what the user answered.
import { z } from "zod";

export const zReader = z.object({ app: z.string(), allowed: z.boolean() });
export type Reader = z.infer<typeof zReader>;

const zReaders = z.object({
    edges: z.array(z.object({ node: zReader })),
});

/** What the wallet's client plugin answered `readers`, as the rows a page lists. */
export const readersOf = (answer: unknown): Reader[] =>
    zReaders.parse(answer).edges.map((edge) => edge.node);
