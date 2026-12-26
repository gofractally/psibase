// Vitest uses development React, which supplies act() directly. PsiDE's
// production React host supplies its own flushSync and timer adapters.
import { act } from "react";
import * as vitest from "vitest";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
export const suite = () => vitest;
export { act };
export const observe = <T>(store: T) => store;
export async function settle() {
    await act(async () => {
        await new Promise<void>((resolve) => setImmediate(resolve));
    });
}
