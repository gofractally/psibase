import QueryKey from "@/lib/query-keys";

import { queryClient } from "@shared/lib/query-client";

import { usePluginMutation } from "./use-plugin-mutation";

export const useSetAccountSources = () =>
    usePluginMutation<[string[]]>(
        {
            service: "config",
            intf: "packaging",
            method: "setAccountSources",
        },
        {
            error: "Failed setting sources",
            loading: "Setting sources...",
            success: "Set sources",
            isStagable: true,
            onSuccess: (_, status) => {
                if (status.type == "executed") {
                    queryClient.invalidateQueries({
                        queryKey: QueryKey.sources(),
                    });
                    queryClient.invalidateQueries({
                        queryKey: QueryKey.availablePackages(),
                    });
                    queryClient.invalidateQueries({
                        queryKey: QueryKey.installedPackages(),
                    });
                }
            },
        },
    );
