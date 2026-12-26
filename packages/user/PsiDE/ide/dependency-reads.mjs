// Network reads belong to the running IDE and CLI. Keep the pinned build
// driver, offline SDK selection and supplied local schema sources unchanged.
import {
  checkDependencies as check,
  checkReleaseDependencies as checkRelease,
  dependencyTool as tool,
  readLock,
} from "./interface-project.mjs";

function remote(files, network, prefix = "") {
  const lock = files.get(prefix + "dependencies.lock");
  if (!network || !lock) return;
  let api, names;
  const pending = new Map();
  return {
    async contract(account) {
      if (!api) {
        const snapshot = readLock(new Map([["dependencies.lock", lock]]));
        names = Object.keys(snapshot.interfaces).sort();
        api = (await import("./store-read.mjs")).networkContracts(network);
      }
      // The checker consumes accounts in sorted order. Look ahead at most
      // three more public schemas, keeping failures with the correct row.
      const index = names.indexOf(account);
      if (index < 0) throw Error("Dependency changed during the check.");
      for (const name of names.slice(index, index + 4)) {
        if (!pending.has(name)) {
          pending.set(name, api.contract(name).then(
            bytes => ({ bytes }),
            error => ({ error }),
          ));
        }
      }
      const result = await pending.get(account);
      pending.delete(account);
      if ("error" in result) throw result.error;
      return result.bytes;
    },
    // These reads are conditional on the preceding checks for this account.
    plugin: account => api.plugin(account),
    querySchema: account => api.querySchema(account),
  };
}

export function checkDependencies(files, options = {}) {
  const target = options.target ?? remote(files, options.network);
  return check(files, { ...options, target });
}

export function dependencyTool(files, options = {}) {
  if (options.action !== "check" || options.target) return tool(files, options);
  return tool(files, { ...options, target: remote(files, options.network) });
}

// Each review gets fresh reads, including the mandatory check after staging.
export function checkReleaseDependencies(files, network, prior, target) {
  return checkRelease(files, network, prior, target ?? remote(files, network, "source/"));
}
