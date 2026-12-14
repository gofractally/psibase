// THE LIBRARIES KEPT AS FILES (`vendor/`): each is the bytes `vendor/VENDORED.md` says it is.
import assert from "node:assert/strict";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { VENDOR } from "../build.mjs";

const vendor = path.join(path.dirname(fileURLToPath(import.meta.url)), "../vendor");
/** The first table's rows: file, bytes, sha256. */
const table = [...fs.readFileSync(path.join(vendor, "VENDORED.md"), "utf8").matchAll(/^\| `([a-z0-9-]+\.mjs)` \|.*\| (\d+) \| `([0-9a-f]{64})` \|$/gm)].map((m) => ({ file: m[1], bytes: Number(m[2]), sha256: m[3] }));

// THE FAULTS: a library file changed by one byte; a file put in the folder that the table does not name; the site
// built from a file the table does not name.
test("every library file is the bytes the table names, and the folder and the site hold no other", () => {
    assert.equal(table.length, 3);
    for (const { file, bytes, sha256 } of table) {
        const data = fs.readFileSync(path.join(vendor, file));
        assert.equal(data.length, bytes, file);
        assert.equal(crypto.createHash("sha256").update(data).digest("hex"), sha256, file);
    }
    const named = table.map((row) => row.file).sort();
    assert.deepEqual(fs.readdirSync(vendor).filter((name) => name.endsWith(".mjs") || name.endsWith(".js")).sort(), named);
    assert.deepEqual(VENDOR.map((name) => name.replace("vendor/", "")).sort(), named);
});
