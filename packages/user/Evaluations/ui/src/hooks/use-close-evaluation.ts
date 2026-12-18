import { useMutation } from "@tanstack/react-query";
import { useNavigate } from "react-router-dom";
import { z } from "zod";

import { EVALUATIONS_SERVICE } from "@/lib/constants";
import { queryClient } from "@shared/lib/query-client";
import { supervisor } from "@shared/lib/supervisor";

// eslint-disable-next-line @typescript-eslint/no-unused-vars
const Params = z.object({
    evaluationId: z.number(),
});

export const useCloseEvaluation = () => {
    const navigate = useNavigate();
    return useMutation({
        mutationFn: async (params: z.infer<typeof Params>) => {
            void (await supervisor.functionCall({
                method: "close",
                service: EVALUATIONS_SERVICE,
                intf: "admin",
                params: [params.evaluationId],
            }));
            // The evaluation as its pages show it is read again: nothing
            // else reads it after this command (the shared query client
            // reads nothing again by itself, gofractally/psibase#2583).
            // (The command does not name the owner: every owner's evaluation of this number.)
            void queryClient.invalidateQueries({
                predicate: (query) =>
                    query.queryKey[0] === "evaluation" &&
                    query.queryKey[2] === params.evaluationId,
            });
            navigate(`/`);
        },
    });
};
