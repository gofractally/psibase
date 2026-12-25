# __ACCOUNT__

Choose **Build**, then **Test UI** above the PsiDE preview. The test starts from a fresh page and uses `test/ui.json`. Each row clicks an optional button ID and checks the text of an element. No installation is needed. The command-line checks below are optional.

Open this project in PsiDE and choose Build. The table planner starts with 37 guests at tables for eight. You need five tables and have three seats left. Switch to tables for six to see seven tables and five spare seats.

## How it works

PsiDE compiles the standalone C++ function in `src/check.cpp` to WebAssembly. The React page imports its exports from `pside:wasm` and calls `wasm.tables(guests, seats)`. The C++ source uses no standard library or system headers. This template needs no service or external packages.

## Make it your own

1. Change the table sizes in `src/main.tsx` or the calculation in `src/check.cpp`. If you rename the exported function, update the call in React too.
2. Edit `src/style.css` and the title in `index.html`. Keep the file names in `pside.json` in sync with your entry points.
3. Set the target account in `release/psibase.json`. Keep its policy in sync with `release/site/_csp` so the browser can load the Wasm module.
4. Replace the profile, listing, icon and terms under `release/`. Include screenshots of your app before submitting it. Everything under `release/` is public. Keep credentials outside the project.
5. Run `node --test test/project.test.mjs`. Build the app and test the preview. With eight seats per table, 40 guests fill five tables and 41 guests need six. Verify the final release from its source snapshot.

## Store artwork and listing

Everything under `release/` travels with the public app. Edit the bundled artwork directly as SVG.

| File under release/ | Before submitting |
| --- | --- |
| `profile.json` | Choose a one-line name of 1–40 bytes and a summary of at most 100 bytes. Choose the closest store category. Only add `links.source` when you have a real HTTPS repository URL. |
| `appstore/listing.md` | Describe what people can do. Use simple Markdown, without raw HTML or embedded images. |
| `terms-of-service.md` | Cover the actual limits of the app, data retention and permissions. Each Markdown file is limited to 32 KiB. |
| `appstore/img/icon.svg` | Fill the 120 × 120 square. Keep the symbol inside the central 72 × 72 area. The store masks corners. Limit the file to 3,072 bytes. |
| `appstore/img/banner.svg` | Use a 1200 × 500 canvas and leave room at left for the store title. Limit the file to 6,144 bytes. |
| `appstore/img/screenshot-1.jpg` | Replace this capture after changing the interface. Keep one to six genuine screenshots numbered from 1 without gaps. Use JPG, PNG or WebP, at most 262,144 bytes each. |

For all screenshots use one resolution, either 750 × 1334 for mobile or 1280 × 800 for desktop. Keep SVGs drawing-only, with no script, text, external references or embedded images. Credit any third-party artwork in `release/appstore/CREDITS.md` with its source, license and attribution.

## Repeat a release build

Use Node 22 or newer for tests and the standalone PsiDE CLI. Run these commands from the project root with `pside` on your path, or replace it with `node /path/to/PsiDE/pside.mjs`. The browser edition can also save a local Git commit and export a bundle for another machine.

```sh
node --test test/*.test.mjs
pside build . --out ../preview
```

Every release includes **all project files** under `source/`. Check the listing, screenshots, tests and SDK lock. Remove secrets before sharing or publishing. In PsiDE, choose **Verify** and check the files in the rebuild report. In the terminal, run the following.

```sh
pside build . --release --out ../release-build
pside verify ../release-build
```

The `artifacts` recipe in `pside.json` also emits `site/tables.wasm` for independent byte comparison. Update that recipe when you change the module name or entry path.

Version history is optional. For a clean Git checkout with a matching SDK lock, `--release` also creates a detached build record. Use `pside verify . --record ../release-build.pside.json` to check the record. Stage the reviewed folder through Files, then approve the exact release in the App Store. Creating a first listing is a separate action.
