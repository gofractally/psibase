# __ACCOUNT__

Choose **Build**, then **Test UI** above the PsiDE preview. The test starts from a fresh page and uses `test/ui.json`. Each row clicks an optional button ID and checks the text of an element. No installation is needed. The command-line checks below are optional.

Open this folder in PsiDE and choose Build. Try the checklist, then change the steps in `src/main.tsx` and rebuild. The starter uses React and CSS from the prepared web SDK. It requires no application service.

## Design for Home

Home shows the network, app icon, app name and signed-in Psibase account around the app frame. Start with the current task and its controls. Use a descriptive page heading and keep the document title and App Store artwork. Keep identities that clarify a decision, such as the recipient in a payment review.

## Make it your own

1. Edit `src/main.tsx`, `src/style.css` and the page title in `index.html`.
2. Set the target account in `release/psibase.json`. Keep the policy there in sync with `release/site/_csp`.
3. Replace the example profile, listing, icon and terms under `release/`. Include screenshots of your actual app before submitting it.
4. Check the project with `node --test test/project.test.mjs`. Verify the final release from its source snapshot.

PsiDE reads `pside.json` to find the entry point. Everything under `release/` is public in a deployed build. Keep credentials outside this project.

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

Version history is optional. For a clean Git checkout with a matching SDK lock, `--release` also creates a detached build record. Use `pside verify . --record ../release-build.pside.json` to check the record.

## Publish from Home

Open PsiDE in Home, select **Deploy** and confirm the app account. The first time, Files suggests enough storage for about three similar releases. You can adjust the amount. PsiDE keeps earlier releases in your Files folder. To increase the allowance later, open **Files → Apps → PsiDE**.

Check the folder, content ID, app name, summary and category on the App Store approval page. **Publish and list** activates the site and creates or updates its public listing in one transaction. The site includes the complete source snapshot. Remove secrets before publishing.
