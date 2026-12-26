import type { DeveloperRelease } from "./developer.mjs";

export type ApiType = {
    section: string;
    name: string;
    signature: string;
    description: string;
    example?: string;
    auth?: string;
    emits?: string;
    origin: string;
    scope: string;
};
export type Method = ApiType & {
    parameters: { name: string; type: string; description: string }[];
    result: string;
    returns: string;
};
export function releaseMethods(release: DeveloperRelease): Method[];
export function releaseTypes(release: DeveloperRelease): ApiType[];
