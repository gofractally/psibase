import { useMutation } from "@tanstack/react-query";
import { z } from "zod";

import { EVALUATIONS_SERVICE } from "@/lib/constants";
import { zAccount } from "@shared/lib/schemas/account";
import { queryClient } from "@shared/lib/query-client";
import { supervisor } from "@shared/lib/supervisor";

// eslint-disable-next-line @typescript-eslint/no-unused-vars
const Params = z.object({
    owner: zAccount,
    evaluationId: z.number(),
    groupNumber: z.number(),
});

export const useAttest = () =>
    useMutation({
        mutationFn: async (params: z.infer<typeof Params>) => {
            void (await supervisor.functionCall({
                method: "attest",
                service: EVALUATIONS_SERVICE,
                intf: "user",
                params: [params.owner, params.evaluationId, params.groupNumber],
            }));
            // The evaluation as its pages show it is read again: nothing
            // else reads it after this command (the shared query client
            // reads nothing again by itself, gofractally/psibase#2583).
            void queryClient.invalidateQueries({
                queryKey: ["evaluation", params.owner, params.evaluationId],
            });
        },
    });
