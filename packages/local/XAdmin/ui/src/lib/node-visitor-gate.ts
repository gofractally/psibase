// This node's own gate (src/lib/visitor-gate.ts), asked as the admin pages
// ask every other service of the node: x-http's host, through `adminFetch`.
import { siblingUrl } from "@psibase/common-lib";

import { adminFetch } from "./admin-fetch";
import { visitorGate } from "./visitor-gate";

export const nodeVisitorGate = visitorGate(
    adminFetch,
    siblingUrl(null, "x-http", "/identity_gate"),
);
