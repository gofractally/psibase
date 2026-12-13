// WHICH PACKAGES A CHAIN IS BOOTED WITH (gofractally/psibase#2529).
//
// The node's `/packages/index.json` lists packages of two scopes:
//
//   "network"   a chain's packages (services, their pages, the templates)
//   "local"     the node's own services (XAdmin, XBasic, ...): they run on
//               the node, beside any chain, and import what only the node
//               gives. They are installed from the Packages page.
//
// A node service handed to a boot fails it part-way, and a boot that fails
// part-way leaves a chain that cannot be finished (src/lib/boot-run.ts).
// So the Create flow passes through here twice: the list its picker offers
// (`chainPackages`), and the list handed to the boot (`bootPackageList`),
// which refuses a node service by name whatever the picker did.
//
// Nothing here reads the wasm: the page gives the resolver
// (src/lib/get-required-packages.ts), a test its own
// (test/chain-packages.test.mjs).
import type { PackageInfo } from "../types.ts";

/** Not one of the node's own services. (A package with no scope, from an older index, is a chain's.) */
export const isChainPackage = (pack: { scope?: string }) => pack.scope === undefined || pack.scope === "network";

/** The packages a chain can be booted with: what the Create flow's picker offers. */
export const chainPackages = <P extends { scope?: string }>(index: P[]): P[] => index.filter(isChainPackage);

const idOf = (pack: { name: string; version: string }) => `${pack.name}:${pack.version}`.replaceAll("^", "");

const refuse = (packs: { name: string; scope?: string }[]) => {
    const local = packs.filter((pack) => !isChainPackage(pack)).map((pack) => pack.name);
    if (local.length === 0) return;
    throw new Error(
        `${local.join(", ")} ${local.length === 1 ? "is a node service, not a chain package" : "are node services, not chain packages"}: a chain cannot be booted with ${local.length === 1 ? "it" : "them"}. Node services are installed from the Packages page. Nothing was sent to the chain.`,
    );
};

/**
 * The packages of a boot: those chosen (`chosenIds`, as src/lib/get-id.ts
 * names them) and what they depend on, looked for among the chain's
 * packages only. A node service among the chosen, or in what `resolve`
 * gives back, is refused by name: nothing is resolved or built.
 */
export const bootPackageList = (index: PackageInfo[], chosenIds: string[], resolve: (index: PackageInfo[], names: string[]) => PackageInfo[]): PackageInfo[] => {
    const chosen = index.filter((pack) => chosenIds.includes(idOf(pack)));
    refuse(chosen);
    const required = resolve(chainPackages(index), chosen.map((pack) => pack.name));
    refuse(required);
    return required;
};

/** The same refusal, where the list is already made (src/lib/boot-chain.ts, before a transaction is built). */
export const refuseNodeServices = refuse;
