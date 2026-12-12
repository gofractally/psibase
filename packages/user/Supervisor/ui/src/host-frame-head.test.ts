// @vitest-environment node
import { describe, expect, it } from "vitest";

import { hostFrameHead, workerScriptOf } from "./host-frame-head";

const built = `<!doctype html>
<html lang="en">
    <head>
        <link rel="preload" href="/common/chainid" as="fetch" crossorigin="anonymous" />
        <link rel="modulepreload" href="/common/common-lib.js" />
        <script type="module" crossorigin src="/assets/host-entry-abc.js"></script>
        <link rel="stylesheet" crossorigin href="/assets/index-xyz.css">
    </head>
    <body></body>
</html>`;

describe("the head of the host-only frame's page", () => {
    const worker = workerScriptOf([{ source: "an asset" }, { code: 'const u="/assets/other-12345678.js"' }, { code: 'new SharedWorker("/assets/worker-CNUOu2xC.js",{name:n})' }]);
    it("the shared worker's script is found by the name the bundle gives it", () => {
        expect(worker).toBe("/assets/worker-CNUOu2xC.js");
        expect(workerScriptOf([{ code: "nothing of a worker" }])).toBeUndefined();
    });
    it("asks for the worker's script ahead as a prefetch, never as a preload: a document cannot use a shared worker's script, and Chrome warns of every preload a document does not use", () => {
        const head = hostFrameHead(built, worker);
        expect(head).toContain('<link rel="prefetch" href="/assets/worker-CNUOu2xC.js" />');
        // The only preload left is the one this document does use (host-entry fetches /common/chainid).
        expect(head.match(/rel="preload"[^>]*>/g)).toEqual(['rel="preload" href="/common/chainid" as="fetch" crossorigin="anonymous" />']);
        expect(head).not.toMatch(/as="script"/);
    });
    it("loads no stylesheet (the frame draws nothing), and names nothing when the bundle has no worker", () => {
        expect(hostFrameHead(built, worker)).not.toContain("stylesheet");
        expect(hostFrameHead(built, undefined)).not.toMatch(/prefetch|worker/);
    });
});
