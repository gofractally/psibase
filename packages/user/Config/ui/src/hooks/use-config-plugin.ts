import { CONFIG } from "@/lib/services";

import { queryClient } from "@shared/lib/query-client";

import { usePluginMutation } from "./use-plugin-mutation";

export const useConfigPlugin = (
    method: string,
    meta: { loading: string; success: string; error: string },
) =>
    usePluginMutation(
        {
            intf: "producers",
            service: CONFIG,
            method,
        },
        {
            error: meta.error,
            loading: meta.loading,
            success: meta.success,
            isStagable: true,
            // (The producers' names, as the resource providers' page asks them.)
            onSuccess: (_params, status) => {
                if (status.type == "executed")
                    void queryClient.invalidateQueries({
                        queryKey: ["producers"],
                    });
            },
        },
    );
