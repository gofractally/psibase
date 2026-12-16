import { processPackages } from "@/lib/package-status";
import { ProcessedPackage } from "@/lib/zod/common-package";

import { useAvailablePackages } from "./use-available-packages";
import { useInstalledPackages } from "./use-installed-packages";

export const usePackages = (): {
    isLoading: boolean;
    data: ProcessedPackage[];
} => {
    const {
        data: installedPackagesData,
        isLoading: isLoadingInstalledPackages,
    } = useInstalledPackages();
    const {
        data: availablePackagesData,
        isLoading: isLoadingAvailablePackages,
    } = useAvailablePackages();

    const processed = processPackages(
        installedPackagesData || [],
        availablePackagesData || [],
    );

    return {
        data: processed,
        isLoading: isLoadingAvailablePackages || isLoadingInstalledPackages,
    };
};
