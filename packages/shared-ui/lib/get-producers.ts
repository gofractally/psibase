import { z } from "zod";

import { graphqlAuth } from "@shared/lib/graphql/graphql-auth";
import { producers } from "@shared/lib/plugins";
import { zAccount } from "@shared/lib/schemas/account";

// Only what the callers read is asked: each producer's name. None of them
// reads a producer's signing claim, so the query does not select it.
const zProducerReturn = z.object({
    name: zAccount,
});

export type Producer = z.infer<typeof zProducerReturn>;

export const getProducers = async (): Promise<Producer[]> => {
    const data = await graphqlAuth(
        producers.authorized.graphql,
        `
            {
                producers {
                    name
                }
            }
        `,
    );

    const response = z
        .object({
            producers: z.array(zProducerReturn),
        })
        .parse(data);

    return response.producers;
};
