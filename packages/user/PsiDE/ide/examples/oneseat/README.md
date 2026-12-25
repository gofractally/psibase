# One Seat

One place is available at a linocut workshop. Alice and Bob are simulated guests in a single browser tab. This example requires no service, wallet or network. It cannot reserve a real seat.

## Try the rules

Open the project in PsiDE and choose Build. Reserve as Alice. Try reserving and canceling as Bob while Alice holds the seat. Neither attempt should change the holder. Cancel as Alice, then reserve as Bob. Reload to start again.

The page in `src/main.tsx` uses the pure function in `src/rules.mjs`. The tests run the same function directly. All four controls stay available so you can exercise invalid transitions too. State lives only in this page. A shared booking app would enforce its rules in a service and authenticate each guest.

## Make it your own

Change the event, seat policy and illustrations. Keep `release/psibase.json` in sync with `release/site/_csp` and review the target account before deployment. Every file under `release/` is public.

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

Verify the preview first. Use this directory as its own Git repository. Review and commit the source, listing, screenshots, tests and `pside.lock`. Keep ordinary files with their original bytes. Avoid symlinks, executable bits, hidden source files and generated output here. With the working tree matching a commit, run the release checks.

```sh
pside build . --release --out ../release-build
pside verify . --record ../release-build.pside.json
```

Keep the build record beside the output. It ties the Git commit and tree to the SDK digest and release fingerprint. Anyone checking the record needs the matching source and SDK. Stage the reviewed folder through Files, then approve the exact release in the App Store. Creating a first listing is a separate action.
