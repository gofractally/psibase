// In the place of the page's one hooks module (`/hooks.js`): every call goes to the hooks the test set.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { world } from "./world";

/** False: the page is shown as it is against a network (the sample's wording is the sample walk's). */
export const SAMPLE = false;
export const hooks = new Proxy({} as Record<string, (...args: any[]) => any>, {
    get: (_target, name: string) => world.hooks[name],
});
