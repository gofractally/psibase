import { getRequiredPackages } from "@/lib/get-required-packages";
import { PackageInfo } from "@/types";

export const bootTemplates = ["dev", "prod", "priv"] as const;

export type BootTemplate = (typeof bootTemplates)[number];

// The set of packages each template boots, by its name in the node's
// package list. The names of the sets are fixed here and nowhere else in
// the page.
const bootPackageName: Record<BootTemplate, string> = {
    dev: "DevDefault",
    prod: "ProdDefault",
    priv: "PrivDefault",
};

/**
 * THE TEMPLATES THE FIRST STEP OF CREATE OFFERS: those whose set the
 * node's package list names, in the order the cards have. `packages`: the
 * chain's packages of the list (src/lib/chain-packages.ts).
 *
 * A list is not always the base's, which names all three: a network's own
 * list names what that network is made from (one set, as a rule). The
 * page drew its cards only where a list named both DevDefault and
 * ProdDefault, so on such a list nothing could be chosen and no chain
 * made (gofractally/psibase#2395; test/create-templates.test.mjs).
 */
export const offeredTemplates = (packages: { name: string }[]): BootTemplate[] =>
    bootTemplates.filter((template) => packages.some((pack) => pack.name === bootPackageName[template]));

/**
 * WHAT THE FIRST STEP SAYS IN PLACE OF CARDS where the list names none of
 * the sets: so, and what the list holds. Nothing where a set is offered.
 * (The packages are then chosen by hand, under "Advanced" in the summary:
 * the page goes on without a template.)
 */
export const noTemplateWords = (packages: { name: string }[]): string | undefined => {
    if (offeredTemplates(packages).length > 0) return undefined;
    const none = `This node's package list names none of the sets a network is made from here (${bootTemplates.map((template) => bootPackageName[template]).join(", ")})`;
    if (packages.length === 0) return `${none}: it holds no package for a chain, so no network can be made from it.`;
    return `${none}: it holds ${packages.length} package${packages.length === 1 ? "" : "s"} for a chain, to be chosen under "Advanced" in the summary, after Continue.`;
};

export const getDefaultSelectedPackages = (
    template: BootTemplate | undefined,
    packages: PackageInfo[],
): PackageInfo[] => {
    if (!template || packages.length == 0) return [];

    const relevantPackageName = bootPackageName[template];
    const relevantPackage = packages.find(
        (pack) => pack.name === relevantPackageName,
    );
    if (!relevantPackage)
        throw new Error(
            `Failed to find relevant package for ${relevantPackageName}`,
        );

    return getRequiredPackages(packages, [relevantPackageName]);
};
