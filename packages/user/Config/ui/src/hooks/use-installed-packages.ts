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
            // (The hash is 32 bytes. One that did not arrive as bytes is left out, and the package then reads as
            // changed: lib/package-status.ts.)
            return result.map((row): InstalledPackage => {
                const bytes =
                    row.sha256 instanceof Uint8Array
                        ? row.sha256
                        : Array.isArray(row.sha256)
                          ? Uint8Array.from(row.sha256 as number[])
                          : undefined;
                return { ...PackageSchema.parse(row.meta), sha256: bytes };
            });
        },
    });
