import type { ManifestPayload, PackageMeta } from "./package-extraction";

import { siblingUrl } from "@psibase/common-lib";

import { adminFetch } from "../admin-fetch";
import { failedStep } from "../failed-answer";

/**
 * Call the preinstall API endpoint
 */
export async function callPreinstall(meta: PackageMeta): Promise<void> {
    const response = await adminFetch(
        `${siblingUrl(null, "x-packages", "/preinstall")}`,
        {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(meta),
        },
    );

    if (!response.ok) {
        throw new Error(await failedStep("Failed to install package", response));
    }
}

/**
 * Call the manifest API endpoint
 */
export async function installManifest(
    sha256: string,
    payload: ManifestPayload,
): Promise<void> {
    const response = await adminFetch(
        `${siblingUrl(null, "x-packages", "/manifest")}/${sha256.toUpperCase()}`,
        {
            method: "PUT",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(payload),
        },
    );

    if (!response.ok) {
        throw new Error(await failedStep("Failed to install package", response));
    }
}

/**
 * Call the postinstall API endpoint
 */
export async function callPostinstall(meta: PackageMeta): Promise<void> {
    const response = await adminFetch(
        `${siblingUrl(null, "x-packages", "/postinstall")}`,
        {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(meta),
        },
    );

    if (!response.ok) {
        throw new Error(await failedStep("Failed to install package", response));
    }
}
