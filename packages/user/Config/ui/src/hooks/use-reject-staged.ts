import { useNavigate } from "react-router-dom";

import { proposalsChanged } from "@/lib/after-command";
import { getStagedTx } from "@/lib/get-staged-tx";
import { CONFIG } from "@/lib/services";

import { usePluginMutation } from "./use-plugin-mutation";

export const useRejectStaged = () => {
    const navigate = useNavigate();

    return usePluginMutation<[number]>(
        {
            intf: "staged",
            method: "reject",
            service: CONFIG,
        },
        {
            error: "Failed rejecting proposal",
            loading: "Rejecting proposal",
            success: "Rejected proposal",
            isStagable: false,
            onSuccess: async (args) => {
                proposalsChanged();
                const id = args[0];

                const res = (await getStagedTx(id)).details;
                if (!res) {
                    navigate("/pending-transactions");
                }
            },
        },
    );
};
