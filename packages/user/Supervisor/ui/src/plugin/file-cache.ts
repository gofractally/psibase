// Plugin files kept on the device.
//
// A plugin's file was asked for on every page load, and the node answered
// "not changed" for each: one request per plugin to learn nothing. Here the
// supervisor keeps the files itself and, at start-up, asks the `sites`
// service ONE question: what is the hash of each of these files now? A file
// whose hash is the one kept is used without a request.
//
// What makes a kept file safe to use:
//   - it is stored under the version the node itself named in the answer
//     that carried the bytes (the ETag header, which is the start of the
//     file's hash), so bytes and version cannot be from different moments;
//   - it is used only when `sites` says, in this page load, that the file's
//     hash still starts with that version.
// This is not content-addressed: the hash `sites` names is of the bytes as
// stored (compressed), and the browser hands over decoded bytes, so a kept
// file cannot be checked against it. Its integrity rests on the version
// header and the body having arrived in one answer.
// A file that changes while a page is open is not swapped under it: the
// page keeps running what it loaded, as before.
//
//
// AN APP WHOSE SITE IS IN FILES (the `ipfs` service; the folder `site` of
// the app's account, gofractally/psibase#2443) names a file's version by
// its content id: the ETag is the id, and Files is asked, in one more
// request for all such files (`/plugin-ids`), what id each path of a
// `site` folder has now. The id is the hash of the file AS IT IS STORED,
// and a plugin file is stored compressed (Brotli, gofractally/psibase#2430):
// the node sends the stored bytes with `Content-Encoding: br`, the browser
// decodes them, and what is kept here is the decoded file under the id of
// the stored one. So, as with `sites`, a kept file cannot be checked
// against its version here; the ETag and the body arrived in one answer,
// and `/plugin-ids` names the same id that answer's ETag did (both are
// the entry's id in the site folder). It
// is asked only for the files `sites` does not know. (An app whose server
// serves another folder than `site` gets no saving: the id asked about is
// not the one its host names, so the file is asked of the node as before.)
//
// Everything here is only a saving. Any failure (no Cache API, the header
// not readable, the question refused) leaves the plain request, as before.
import { siblingUrl } from "@psibase/common-lib";

import { guestFetchOptions } from "../guest-session";

const CACHE = "psibase-plugin-files-v1";
// The node's ETag. From `sites`: the first 8 bytes of the file's hash, in
// hex. From Files: the file's content id (CIDv1, base32, lower case).
const HASH_VERSION = /^[0-9a-f]{16}$/;
const ID_VERSION = /^b[a-z2-7]{58}$/;
const VERSION = /^(?:[0-9a-f]{16}|b[a-z2-7]{58})$/;
// What a service name or a plugin's path is made of.
const PLAIN = /^[a-z0-9./_-]+$/i;
// The node answers for at most 256.
const MOST_FILES = 200;

export interface FileId {
    service: string;
    /** Begins with "/". */
    path: string;
}

const store = async (): Promise<Cache | undefined> => {
    try {
        return await window.caches.open(CACHE);
    } catch {
        return undefined;
    }
};

const keyOf = (url: string, version: string) => `${url}?v=${version}`;

/** The version a quoted or weak ETag header names; nothing if it is not the node's form. */
export const versionOf = (etag: string | null): string | undefined => {
    const v = (etag ?? "").replace(/^W\//, "").replace(/^"|"$/g, "").toLowerCase();
    return VERSION.test(v) ? v : undefined;
};

/**
 * What `sites` says each file's version is now, in one request. A file it
 * does not know is absent from the answer. Nothing at all if the question
 * could not be asked or answered.
 */
export const currentVersions = async (
    files: FileId[],
): Promise<Map<string, string> | undefined> => {
    const asked = files
        .filter((f) => PLAIN.test(f.service) && PLAIN.test(f.path))
        .slice(0, MOST_FILES);
    if (asked.length === 0) return new Map();
    try {
        const url = siblingUrl(null, "sites", "/plugin-hashes");
        const options = guestFetchOptions(url);
        const res = await fetch(url, {
            method: "POST",
            headers: {
                ...((options?.headers as Record<string, string>) ?? {}),
                "Content-Type": "application/json",
            },
            body: JSON.stringify({
                files: asked.map((f) => ({ site: f.service, path: f.path })),
            }),
        });
        if (!res.ok) return undefined;
        const { hashes } = (await res.json()) as { hashes?: (string | null)[] };
        if (!Array.isArray(hashes) || hashes.length !== asked.length) return undefined;
        const versions = new Map<string, string>();
        const unknown: FileId[] = [];
        asked.forEach((f, i) => {
            const hash = hashes[i];
            const version =
                typeof hash === "string" ? hash.slice(0, 16).toLowerCase() : undefined;
            if (version && HASH_VERSION.test(version)) versions.set(fileKey(f), version);
            else unknown.push(f);
        });
        // What `sites` does not know may be a file of a site kept in Files.
        for (const [key, id] of await idsInFiles(unknown)) versions.set(key, id);
        return versions;
    } catch {
        return undefined;
    }
};

/**
 * The content id each of `files` has now in the folder `site` of its
 * service's files, in one request to Files. A file that is not there is
 * absent; so is every file if the question could not be asked or answered
 * (a network without Files): those are asked of the node as before.
 */
const idsInFiles = async (files: FileId[]): Promise<Map<string, string>> => {
    const ids = new Map<string, string>();
    if (files.length === 0) return ids;
    try {
        const url = siblingUrl(null, "ipfs", "/plugin-ids");
        const options = guestFetchOptions(url);
        const res = await fetch(url, {
            method: "POST",
            headers: {
                ...((options?.headers as Record<string, string>) ?? {}),
                "Content-Type": "application/json",
            },
            body: JSON.stringify({
                files: files.map((f) => ({ site: f.service, path: f.path })),
            }),
        });
        if (!res.ok) return ids;
        const answer = (await res.json()) as { ids?: (string | null)[] };
        if (!Array.isArray(answer.ids) || answer.ids.length !== files.length) return ids;
        files.forEach((f, i) => {
            const id = answer.ids![i];
            if (typeof id === "string" && ID_VERSION.test(id)) ids.set(fileKey(f), id);
        });
    } catch {
        // Only a saving.
    }
    return ids;
};

export const fileKey = (f: FileId) => `${f.service}${f.path}`;

/** Whether any version of the file at `url` is kept. */
export const keepsAny = async (url: string): Promise<boolean> => {
    const c = await store();
    if (!c) return false;
    try {
        return (await c.keys(url, { ignoreSearch: true })).length > 0;
    } catch {
        return false;
    }
};

/** The kept bytes of `url` at `version`, if they are kept. */
export const keptFile = async (
    url: string,
    version: string,
): Promise<Uint8Array | undefined> => {
    const c = await store();
    if (!c) return undefined;
    try {
        const hit = await c.match(keyOf(url, version));
        return hit ? new Uint8Array(await hit.arrayBuffer()) : undefined;
    } catch {
        return undefined;
    }
};

/**
 * Keeps the bytes an answer carried, under the version the same answer
 * named, and drops any other version of that file. Does nothing if the
 * answer named no version.
 */
export const keepFile = async (
    url: string,
    etag: string | null,
    bytes: Uint8Array,
): Promise<void> => {
    const version = versionOf(etag);
    if (!version) return;
    const c = await store();
    if (!c) return;
    try {
        const key = keyOf(url, version);
        for (const old of await c.keys(url, { ignoreSearch: true })) {
            if (old.url !== new URL(key, window.location.href).href) {
                await c.delete(old);
            }
        }
        await c.put(
            key,
            new Response(bytes as unknown as BodyInit, {
                headers: { "Content-Type": "application/wasm" },
            }),
        );
    } catch {
        // Only a saving.
    }
};

/** Forgets every kept file. For sign-out and for tests. */
export const dropFiles = async (): Promise<void> => {
    try {
        await window.caches.delete(CACHE);
    } catch {
        // Nothing was kept.
    }
};
