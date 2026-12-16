import { z } from "zod";

import { graphqlAuth } from "@shared/lib/graphql/graphql-auth";
import { config } from "@shared/lib/plugins";
import { zAccount } from "@shared/lib/schemas/account";

const zStagedTx = z.object({
    id: z.number(),
    proposeDate: z.string(),
    proposer: zAccount,
    txid: z.string(),
    autoExec: z.boolean(),
    actionList: z.object({
        actions: z
            .object({
                sender: zAccount,
                method: z.string(),
                service: zAccount,
                // The action's arguments, packed, as hex.
                rawData: z.string(),
            })
            .array(),
    }),
});

const zResponse = z.object({
    account: zAccount,
    accepted: z.boolean(),
});

export const zDataResponse = z.object({
    details: zStagedTx.or(z.null()),
    responses: z.object({
        nodes: zResponse.array(),
    }),
});

export const getStagedTx = async (id: number) => {
    const res = await graphqlAuth(
        config.staged.graphql,
        `
                    {
                        responses(id: ${id}) {
                            nodes {
                                account
                                accepted
                            }
                        }
                        details(id: ${id}) {
                            id
                            autoExec
                            txid
                            proposer
                            proposeDate
                            actionList {
                                actions {
                                    sender
                                    method
                                    service
                                    rawData
                                }
                            }
                        }
                    }
                `,
    );

    return zDataResponse.parse(res);
};
