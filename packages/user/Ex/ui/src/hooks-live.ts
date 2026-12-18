// THE LIVE HOOKS: the client plugin of the app on `ex`, under Home's frame.
// NOT BUILT (package D fills this file). Every member says so, so that a
// build with these hooks shows nothing as working that is not.
import type { ExHooks } from "./hooks";

const notBuilt = (): never => {
    throw new Error("not built");
};

export const hooks: ExHooks = new Proxy({} as ExHooks, { get: () => notBuilt });
