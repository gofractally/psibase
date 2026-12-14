# The player's libraries, kept here as files

The page loads THREE BUILT FILES of three libraries and nothing else of
them. They are kept in this folder byte for byte as their authors built
them (the very bytes every walk ran: the proof, the real page on a node,
the page under the dock), not as dependencies in the root `yarn.lock`.
`build.mjs` copies them into the site and rewrites only the names by
which they import each other.

`test/vendor.test.mjs` recomputes the three hashes below from this table:
a changed file, a file that is not in the table, or a missing one fails.

## The three files

| file here | package | version | the file in the package | bytes | sha256 of the file |
|---|---|---|---|---|---|
| `hls.mjs` | `hls.js` | 1.7.5 | `dist/hls.mjs` | 1499246 | `22a38de3468c162e6da8d6fdb139c06cd2eb7bbcbb90eb857bab80753d7e22e7` |
| `p2p-hlsjs.mjs` | `p2p-media-loader-hlsjs` | 5.0.0 | `dist/p2p-media-loader-hlsjs.es.js` | 30055 | `72b40f01c9d47c945ff3107a5b4ae4153e432c2543577fe2c847857245267d30` |
| `p2p-core.mjs` | `p2p-media-loader-core` | 5.0.0 | `dist/p2p-media-loader-core-hls.es.js` | 379524 | `0ca3bf097dbbd698578de84c46f5c4bb3cacf2aee61aa43d4229c69211bd8364` |

## The packages they came from

The integrity is the registry tarball's, as the tracked
`../../proof/package-lock.json` names it (npm checked each tarball against
it when the proof was installed, with `ignore-scripts=true`).

| package | version | licence | tarball integrity | licence text |
|---|---|---|---|---|
| `hls.js` | 1.7.5 | Apache-2.0 | `sha512-QeE7+eC4fQ5LoeUbfg86tf6M5Nr9LMPMtRCRN42SsKM7AAKGjNULFFlWfKlNZDtBbFBmwQ8VM/pKIcx7TvNE5g==` | `licences/hls.js.txt` |
| `p2p-media-loader-hlsjs` | 5.0.0 | Apache-2.0 | `sha512-VzJ/diJBE7oPrD7ti8usdrAI34gNa5TQlJ7EgTtq6x2SJeRLC+U8Fu/lJrDHVdY1/zSEe9k0Y4P5eg3dWaeZpA==` | `licences/p2p-media-loader-hlsjs.txt` |
| `p2p-media-loader-core` | 5.0.0 | Apache-2.0 | `sha512-UM+buOP0WfDWVQHv7O+ZEVIUb1LlKhCsfIDoHZ8RfJL3RroTJKZ+Z+VVo0aVQMC6hA8iVAZpx0AmMfC3Wxs4aQ==` | `licences/p2p-media-loader-core.txt` |

## What is inside `p2p-core.mjs` that no lockfile shows

`p2p-media-loader-core`'s own build carries its dependencies inside the
one file. These are the 13 packages its tree held when the proof was
installed, at the versions that lock names (14 with the core itself). Two
of them (`@types/debug`, `@types/ms`) are type declarations and put no
code in the file; they are listed because they are in the tree.

| package | version | licence | tarball integrity | licence text |
|---|---|---|---|---|
| `@babel/runtime` | 7.29.19 | MIT | `sha512-+JezpAGYSxs8/Yd+4fNxF/LkLzqd/YXn6RGpTsU4peX1EhXkUUYJ/A4fgEDh74BRCaznV/1jaN7ovUS+xN/Hbg==` | `licences/babel-runtime.txt` |
| `@types/debug` | 4.1.13 | MIT | `sha512-KSVgmQmzMwPlmtljOomayoR89W4FynCAi3E8PPs7vmDVPe84hT+vGPKkJfThkmXs0x0jAaa9U8uW8bbfyS2fWw==` | `licences/types-debug.txt` |
| `@types/ms` | 2.1.0 | MIT | `sha512-GsCCIZDE/p3i96vtEqx+7dBUGXrc7zeSK3wwPHIaRThS+9OhWIXRqzs4d6k1SVU8g91DrNRWxWUGhp5KXQb2VA==` | `licences/types-ms.txt` |
| `@videojs/vhs-utils` | 4.1.3 | MIT | `sha512-hnb5RRi8HgPnnK5fEVHuJo/LoqsAY3xUjBS5dywhXXFC/qRcGRXgRy6qGXfx8ms3rvPMJq1jMVdeplhujxmm3A==` | `licences/videojs-vhs-utils.txt` |
| `@xmldom/xmldom` | 0.8.15 | MIT | `sha512-/5NV/vDALVFDXgLmfsy9TRCBlKwO2LNBFzpzvb9iIj+jR+eSc6DLYYvVOdivT/jm7MtU6TebYuRmzEOI7w40UA==` | `licences/xmldom-xmldom.txt` |
| `debug` | 4.4.3 | MIT | `sha512-RGwwWnwQvkVfavKVt22FGLw+xYSdzARwm0ru6DhTVA3umU5hZc28V3kO4stgYryrTlLpuvgI9GiijltAjNbcqA==` | `licences/debug.txt` |
| `dom-walk` | 0.1.2 | MIT | `sha512-6QvTW9mrGeIegrFXdtQi9pk7O/nSK6lSdXW2eqUspN5LWD7UTji2Fqw5V2YLjBpHEoU9Xl/eUWNpDeZvoyOv2w==` | `licences/dom-walk.txt` |
| `global` | 4.4.0 | MIT | `sha512-wv/LAoHdRE3BeTGz53FAamhGlPLhlssK45usmGFThIi4XqnBmjKQ16u+RNbP7WvigRZDxUsM0J3gcQ5yicaL0w==` | `licences/global.txt` |
| `m3u8-parser` | 7.2.1 | Apache-2.0 | `sha512-doiyBRizXYFn7g9Ss4ZWAq1rF1KGpko6dRUemBakphiLJnmG61XifhQpyfYzgKkJpCE/F40APpEIDaM7PBjA3Q==` | `licences/m3u8-parser.txt` |
| `min-document` | 2.19.2 | MIT | `sha512-8S5I8db/uZN8r9HSLFVWPdJCvYOejMcEC82VIzNUc6Zkklf/d1gg2psfE79/vyhWOj4+J8MtwmoOz3TmvaGu5A==` | `licences/min-document.txt` |
| `mpd-parser` | 1.4.1 | Apache-2.0 | `sha512-TGvl1TYJ0A9wvVVguTPYik+bVqiYDr7Lie0xsoFMgcWeZ5Xu8ZgTSNB2QsEZkNJT5aypiTmni2o5gBTq/zBCjA==` | `licences/mpd-parser.txt` |
| `ms` | 2.1.3 | MIT | `sha512-6FlzubTLZG3J2a/NVCAleEhjzq5oxgHyaCU9yYXvcLsvoVaHJq/s5xXI6/XXP6tz7R9xAOtHnSO/tXtF3WRTlA==` | `licences/ms.txt` |
| `process` | 0.11.10 | MIT | `sha512-cdGef/drWFoydD1JsMzuFf8100nZl+GT+yacc2bEced5f9Rjk4z+WtFUTBu9PhOi9j/jfmBPu0mMEY4wIdAF8A==` | `licences/process.txt` |

`dom-walk` names no licence in the lock; its own `package.json` says MIT
and its `LICENCE` file is the MIT text (copied here).

SAID PLAINLY:

- UPDATES ARE BY HAND: fetch the new versions (that needs an approval),
  walk them, replace the files, and rewrite this table.
- A LOCKFILE AUDIT DOES NOT SEE THESE: neither the three libraries nor
  the 13 packages inside the core file are in `yarn.lock`. An advisory
  against any of them is found only by reading this table.
- WHY NOT THROUGH YARN, when `mp4box` is: a `yarn add` of the three would
  have resolved 13 further packages afresh, some at versions never
  walked, to obtain files already held. `mp4box` has no dependencies and
  yarn's lock binds its bytes (DESIGN.md, 7.4).
