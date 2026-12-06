import QueryKey from "@/lib/query-keys";
import { CONFIG } from "@/lib/services";

import { queryClient } from "@shared/lib/query-client";

import { usePluginMutation } from "./use-plugin-mutation";

export const useSetFeeReceiverAccount = () =>
    usePluginMutation<[string, number]>(
        {
            service: CONFIG,
            method: "initBilling",
            intf: "virtualServer",
        },
        {
            error: "Failed setting fee receiver account",
            loading: "Setting fee receiver account.",
            success: "Set fee receiver account",
            isStagable: true,
            onSuccess: ([feeReceiverAccount], status) => {
                if (status.type == "executed") {
                    const updater = (
                        old:
                            | { feeReceiver: string | null; enabled: boolean }
                            | undefined,
                    ) => {
                        if (!old)
                            return {
                                feeReceiver: feeReceiverAccount,
                                enabled: false,
                            };
                        return { ...old, feeReceiver: feeReceiverAccount };
                    };
                    queryClient.setQueryData(
                        [...QueryKey.virtualServer(), "billingConfig"],
                        updater,
                    );
                    // useBillingConfig (shared) uses key ["billingConfig"]; keep cache in sync
                    queryClient.setQueryData(["billingConfig"], updater);
                    void queryClient.invalidateQueries({
                        queryKey: QueryKey.billingToken(),
                    });
                }
            },
        },
    );
