// The maintainer assembly path must use the same generated query as the SDK.
import { readFile, writeFile, mkdir } from "node:fs/promises";
import { join, dirname } from "node:path";
import { liveArtifacts } from "./app-live.mjs";
export async function assembleLive(out, root, app) {
  const wasm = await readFile(join(out, "client/client-plugin.wasm"));
  const name = app === "github" ? "connections" : "repositories";
  const gql = await readFile(
    join(root, "client-plugin/queries", name + ".graphql"),
  );
  for (const [path, data] of await liveArtifacts(wasm, gql, app !== "pside")) {
    await mkdir(dirname(join(out, path)), { recursive: true });
    await writeFile(join(out, path), data);
  }
}
