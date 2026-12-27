import { z } from "zod";

import { graphqlAuth } from "@shared/lib/graphql/graphql-auth";
import { producers } from "@shared/lib/plugins";
import { zAccount } from "@shared/lib/schemas/account";

// Only what the callers read is asked: each producer's account. The
// producers' query service calls it `account` (a producer votes by its
// account); the callers read it as `name`, as they did.
const zProducerReturn = z.object({
    name: zAccount,
});

export type Producer = z.infer<typeof zProducerReturn>;

// The question as the producers' query service is asked it. That
// service's own tests hold this text to its answer
// (packages/system/Producers/query-service/src/tests.rs): when it changes
// here it changes there.
const PRODUCERS = `{ network { producers { account } } }`;

export const getProducers = async (): Promise<Producer[]> => {
    const data = await graphqlAuth(producers.authorized.graphql, PRODUCERS);

    const response = z
        .object({
            network: z.object({
                producers: z.array(z.object({ account: zAccount })),
            }),
        })
        .parse(data);

    return response.network.producers.map((seat) => ({ name: seat.account }));
};
