import { useQuery } from "@tanstack/react-query";

import { InstalledPackage } from "@/lib/package-status";
import QueryKey from "@/lib/query-keys";
import { PackageSchema } from "@/lib/zod/common-package";

import { callPluginFunction, config } from "@shared/lib/plugins";

export const useInstalledPackages = () =>
    useQuery({
        queryKey: QueryKey.installedPackages(),
        queryFn: async () => {
            const result = await callPluginFunction(
                config.packaging.getInstalledPackages,
                [],
            );
            return result.map(
                (row): InstalledPackage => ({
                    ...PackageSchema.parse(row.meta),
                    handle: row.handle,
                }),
            );
        },
    });
