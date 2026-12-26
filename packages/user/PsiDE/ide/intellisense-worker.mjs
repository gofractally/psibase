import { languageSession } from "./typecheck.mjs";
// Compiler and virtual file system live in this worker. Never import a project's
// code, run a build, or fetch a dependency in response to an editor operation.
let session;
async function answer({ id, project, artifacts, edits, query }) {
    if (project) {
        session = undefined;
        session = await languageSession(project, artifacts);
    }
    if (!session)
        throw Error("Reopen the project to start TypeScript.");
    for (const [path, value] of edits ?? [])
        session.update(path, value);
    return { id, result: await session.query(query) };
}
// A cold start can overlap edits. Apply all document versions in arrival order.
let queue = Promise.resolve();
self.onmessage = ({ data }) => {
    queue = queue.then(async () => {
        try {
            self.postMessage(await answer(data));
        }
        catch (reason) {
            self.postMessage({ id: data.id, error: reason instanceof Error ? reason.message : String(reason) });
        }
    });
};
