import { useMutation } from "@tanstack/react-query";
import { z } from "zod";

import { EVALUATIONS_SERVICE } from "@/lib/constants";
import { zAccount } from "@shared/lib/schemas/account";
import { queryClient } from "@shared/lib/query-client";
import { supervisor } from "@shared/lib/supervisor";

const Params = z.object({
    owner: zAccount,
    evaluationId: z.number(),
    groupNumber: z.number(),
    proposal: z.number().array(),
});

export const usePropose = () =>
    useMutation({
        mutationFn: async (params: z.infer<typeof Params>) => {
            const { owner, evaluationId, groupNumber, proposal } =
                Params.parse(params);
            const pars = {
                method: "propose",
                service: EVALUATIONS_SERVICE,
                intf: "user",
                params: [
                    owner,
                    evaluationId,
                    groupNumber,
                    proposal.map(String),
                ],
            };
            console.log("Proposing...", pars);

            void (await supervisor.functionCall(pars));
            // The evaluation as its pages show it is read again: nothing
            // else reads it after this command (the shared query client
            // reads nothing again by itself, gofractally/psibase#2583).
            void queryClient.invalidateQueries({
                queryKey: ["evaluation", owner, evaluationId],
            });
        },
    });
