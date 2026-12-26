// Public, read-only release explorer shared with PsiDE.
export type DeveloperRelease = {
    account: string;
    cid: string;
    latest: string;
    files: Map<string, Uint8Array>;
    source: Map<string, Uint8Array<ArrayBuffer>>;
    metadata: string[];
    project?: { entry?: string; components?: unknown; selfHost?: { app: string; format: number } };
    manifest?: { snapshot?: { head: string; tree: string; branch: string } };
    paths: string[];
    docs: string[];
    schemas: string[];
    repository: { url: string; commit: string; path: string; head: string };
    versions: { version: string; label: string; origin: string }[];
};
export function appAccount(value: unknown): value is string;
export function inspectRelease(network: string, account: string, revision?: string, log?: (line:string)=>void): Promise<DeveloperRelease>;
export function displayFile(data: Uint8Array | undefined, path: string): string;
