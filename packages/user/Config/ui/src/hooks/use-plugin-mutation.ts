import { useMutation } from "@tanstack/react-query";
import { useNavigate } from "react-router-dom";
import z from "zod";

import { proposalsChanged } from "@/lib/after-command";
import { TxStatus, checkLastTx } from "@/lib/check-staging";

import { zAccount } from "@shared/lib/schemas/account";
import { supervisor } from "@shared/lib/supervisor";
import { toast } from "@shared/shadcn/ui/sonner";

export const zParams = z.object({
    intf: zAccount,
    service: zAccount,
    method: z.string(),
});

type Params = z.infer<typeof zParams>;

type Meta<T> = {
    error: string;
    loading: string;
    success: string;
    /** Replaces the default single `supervisor.functionCall` (e.g. multi-step flows). */
    customMutationFn?: (params: T) => Promise<void>;
    mutationKey?: readonly unknown[];
} & (
    | {
          /** When false, skip staged-tx actor history; the call is not a propose-latch. */
          isStagable?: false | undefined;
          onSuccess?: (params: T) => void;
      }
    | {
          isStagable: true;
          onSuccess?: (params: T, status: TxStatus) => void;
      }
);

export const usePluginMutation = <T>(
    { intf, method, service }: Params,
    meta: Meta<T>,
) => {
    const navigate = useNavigate();
    const {
        error,
        loading,
        success,
        isStagable = true,
        onSuccess,
        customMutationFn,
        mutationKey: userMutationKey,
    } = meta;

    return useMutation<void, Error, T, string | number>({
        mutationKey: userMutationKey ?? [service, intf, method],
        onMutate: () => {
            const res = toast.loading(loading);
            return res;
        },
        mutationFn: async (paramsArray) => {
            if (customMutationFn) {
                await customMutationFn(paramsArray);
                return;
            }
            await supervisor.functionCall({
                service,
                intf,
                method,
                params: z.any().array().parse(paramsArray),
            });
        },
        onError: (errorObj, params, id) => {
            console.error({ service, intf, method, params, errorObj }, error);
            toast.error(error, {
                description: errorObj.message,
                id,
            });
        },
        onSuccess: async (_, params, id) => {
            if (isStagable) {
                const lastTx = await checkLastTx();
                if (onSuccess) {
                    onSuccess(params, lastTx);
                }
                if (lastTx.type == "executed") {
                    toast.success(success, {
                        id,
                        description: "Change is live.",
                    });
                } else {
                    // (A proposal the list of pending transactions does not have yet.)
                    proposalsChanged();
                    toast.success(success, {
                        id,
                        description: "Change is proposed.",
                        action: {
                            label: "View",
                            onClick: () => {
                                navigate(
                                    `/pending-transactions/${lastTx.stagedId}`,
                                );
                            },
                        },
                    });
                }
            } else {
                if (onSuccess) {
                    (onSuccess as (params: T) => void)(params);
                }
                toast.success(success, {
                    id,
                });
            }
        },
    });
};
