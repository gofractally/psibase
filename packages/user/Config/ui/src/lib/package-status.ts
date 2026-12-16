import { z } from "zod";

import { compareSemVer } from "@shared/lib/semver";

import { PackageSchema, ProcessedPackage } from "./zod/common-package";

type Package = z.infer<typeof PackageSchema>;

/**
 * An installed package as the chain records it, with the SHA-256 (32 bytes) of the package file it was installed
 * from. `sha256` is absent when the record could not be read as one.
 */
export type InstalledPackage = Package & { sha256?: Uint8Array };

/** A package a source offers; `sha256` is its file's SHA-256 as the source's index writes it (hex). */
export type OfferedPackage = Package & { sha256?: string };

/** The bytes a package index writes as hex; undefined when it is not the hex of 32 bytes. */
export function hashFromIndex(hex: string | undefined): Uint8Array | undefined {
    if (!hex || !/^[0-9a-fA-F]{64}$/.test(hex)) return undefined;
    return Uint8Array.from(hex.match(/../g)!, (pair) => parseInt(pair, 16));
}

/**
 * Whether the file a package was installed from is the file offered. Every build makes its packages at one
 * version, so at equal versions this is the only thing that tells a package that changed. A record without a
 * hash, or either hash unreadable, is not the same file.
 */
export function sameFile(recorded: Uint8Array | undefined, offeredHex: string | undefined): boolean {
    const offered = hashFromIndex(offeredHex);
    if (!recorded || !offered || recorded.length !== 32) return false;
    return recorded.every((byte, i) => byte === offered[i]);
}

/** What the Packages page lists: each package installed or offered, with what can be done about it. */
export function processPackages(
    installedPackages: InstalledPackage[],
    availablePackages: OfferedPackage[],
): ProcessedPackage[] {
    const allPackageNames: string[] = [
        ...new Set([
            ...installedPackages.map((pack) => pack.name),
            ...availablePackages.map((pack) => pack.name),
        ]),
    ];

    const processed = allPackageNames.map((name): ProcessedPackage => {
        const current = installedPackages.find((pack) => pack.name == name);
        const latestAvailable = availablePackages
            .filter((pack) => pack.name == name)
            .sort((a, b) => compareSemVer(b.version, a.version))[0];
        if (current && latestAvailable) {
            const compared = compareSemVer(
                latestAvailable.version,
                current.version,
            );

            if (compared == 0) {
                // The version installed, offered in another file: an update like any other, installed over
                // what is there.
                if (!sameFile(current.sha256, latestAvailable.sha256)) {
                    return {
                        id: current.name,
                        status: "UpdateAvailable",
                        available: latestAvailable,
                        current,
                        changed: true,
                    };
                }
                return {
                    id: current.name,
                    ...current,
                    status: "UpToDate",
                };
            } else {
                if (compared == 1) {
                    return {
                        id: current.name,
                        status: "UpdateAvailable",
                        available: latestAvailable,
                        current,
                    };
                } else {
                    return {
                        id: current.name,
                        status: "RollBackAvailable",
                        current,
                        rollback: latestAvailable,
                    };
                }
            }
        } else if (latestAvailable) {
            return {
                ...latestAvailable,
                id: latestAvailable.name,
                status: "Available",
            };
        } else if (current) {
            return {
                ...current,
                id: current.name,
                status: "InstalledButNotAvailable",
            };
        } else {
            throw new Error("Failed to recognise package");
        }
    });

    const statusPriority: Record<string, number> = {
        UpdateAvailable: 5,
        RollBackAvailable: 4,
        Available: 3,
        InstalledButNotAvailable: 2,
        UpToDate: 1,
    };

    processed.sort((a, b) => {
        if (a.status === b.status) {
            return a.id.localeCompare(a.id);
        } else {
            return statusPriority[b.status] - statusPriority[a.status];
        }
    });

    return processed;
}
