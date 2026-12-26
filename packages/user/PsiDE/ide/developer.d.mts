// Public, read-only release explorer shared with PsiDE.
export type DeveloperRelease = {
    account: string;
    cid: string;
    latest: string;
    files: Map<string, Uint8Array>;
    paths: string[];
    docs: string[];
    schemas: string[];
    repository: { url: string; commit: string; path: string; head: string };
    versions: { version: string; label: string; origin: string }[];
};
export function inspectRelease(network: string, account: string, revision?: string): Promise<DeveloperRelease>;
export function displayFile(data: Uint8Array | undefined, path: string): string;
