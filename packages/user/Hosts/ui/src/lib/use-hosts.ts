// The page's questions, as hooks over the data layer.
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { type Ping, type Sort, data } from "@/data";

export const useHosts = (sort: Sort, country: string) => useQuery({ queryKey: ["hosts", sort, country], queryFn: () => data.hosts({ sort, country }) });
export const useHost = (account: string) => useQuery({ queryKey: ["host", account], queryFn: () => data.host(account) });
export const useReviews = (account: string) => useQuery({ queryKey: ["reviews", account], queryFn: () => data.reviews(account) });
export const useTotals = () => useQuery({ queryKey: ["totals"], queryFn: () => data.totals() });
export const useMyHosts = () => useQuery({ queryKey: ["mine"], queryFn: () => data.myHosts() });
export const usePings = () => useQuery({ queryKey: ["pings"], queryFn: () => data.pings() });
export const useAllowed = (domain: string, ask: boolean) => useQuery({ queryKey: ["allowed", domain], queryFn: () => data.allowed(domain), enabled: ask });

/** Measures hosts one after another, on a press. Each result is shown as it comes. */
export const useMeasure = () => {
    const client = useQueryClient();
    return useMutation({
        mutationFn: async (accounts: string[]) => {
            for (const account of accounts) {
                const ping = await data.ping(account);
                client.setQueryData<Ping[]>(["pings"], (old = []) => [...old.filter((p) => p.account !== account), ping]);
            }
        },
    });
};

export const useSetMyHosts = () => {
    const client = useQueryClient();
    return useMutation({ mutationFn: (list: string[]) => data.setMyHosts(list), onSettled: () => client.invalidateQueries({ queryKey: ["mine"] }) });
};

export const useThisDeviceOnly = () => {
    const client = useQueryClient();
    return useMutation({ mutationFn: (to: { account: string; kept: boolean }) => data.setThisDeviceOnly(to.account, to.kept), onSettled: () => client.invalidateQueries({ queryKey: ["mine"] }) });
};
