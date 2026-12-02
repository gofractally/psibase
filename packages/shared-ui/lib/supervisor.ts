import { type Supervisor, getSupervisor } from "@psibase/common-lib";

import { hostOnlyPage } from "./host-only";

// A LEGACY PAGE uses the supervisor from the start, and says so as this is
// imported, as it always has: `getSupervisor()` loads nothing by itself
// (the supervisor's frame is made at the first call), but from then on
// `clientPlugin()` knows the page has that frame and shares it.
//
// A page that uses ONLY THE HOST (./host-only.ts) says nothing here. If it
// still calls the supervisor (a hook that has no other source, or the
// account menu on a browser where the host cannot say who is signed in),
// the supervisor is asked for at that call and not before: importing this
// file costs such a page nothing.
if (!hostOnlyPage()) getSupervisor();

/**
 * The legacy supervisor, asked for when it is first used. It is the one
 * `getSupervisor()` returns, with every member of it.
 */
export const supervisor: Supervisor = new Proxy({} as Supervisor, {
    get(_, member) {
        const made = getSupervisor();
        const value: unknown = Reflect.get(made, member, made);
        return typeof value === "function" ? value.bind(made) : value;
    },
});
