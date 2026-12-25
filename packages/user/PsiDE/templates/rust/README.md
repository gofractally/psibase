# __ACCOUNT__

Choose **Build**, then **Test UI** above the PsiDE preview. The test starts from a fresh page and uses `test/ui.json`. Each row clicks an optional button ID and checks the text of an element. No installation is needed. The command-line checks below are optional.

Open this folder in PsiDE with its Rust SDK installed and choose Build. The slider and buttons pass guest counts and table sizes to Rust. Try 21 guests at tables of six. You should see four tables and three spare seats. Then try 24 guests to fill every seat.

## Make it your own

1. Edit the exported function in `src/check.rs`. PsiDE compiles one Rust 2021 `#![no_std]` source file to a self-contained Wasm module. It needs no Cargo project or network service.
2. Call your export through `wasm` in `src/main.tsx`. Customize the layout in `src/style.css` and title in `index.html`.
3. Check the target account in `release/psibase.json`. Keep its content policy and `release/site/_csp` in sync. The Wasm module needs the `'wasm-unsafe-eval'` permission.
4. Replace the profile, listing, icon and terms under `release/`. Add screenshots of your finished app. All release files are public.
5. Run `node --test test/project.test.mjs` to check the project files. Commit your source and build that revision before publishing.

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
