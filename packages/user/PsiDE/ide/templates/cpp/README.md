# __ACCOUNT__

Choose **Build** to run the seating planner in PsiDE. With 37 guests at tables for eight, you need five tables and have three seats left. Switch to tables for six to see seven tables and five spare seats. Choose **Test UI** to run the steps in `tests/ui.json` on a fresh page.

## Make it your own

- Edit the C++ calculation in `services/__MODULE__.cpp`. This starter is a freestanding browser Wasm module. It runs locally without a deployed service. Use C++20 without system headers or a standard library.
- Edit `ui/__APP__.tsx` for the React page. It calls `wasm.tables(guests, seats)` through the built-in `pside:wasm` import. A change to the export name must be reflected here.
- Update `ui/style.css` and `ui/index.html` for styling and the page title. Keep `ui/_csp` and the policy in `psibase.json` in sync. This module needs `'wasm-unsafe-eval'`.
- In `pside.json`, `components` describes each source and its role in Application View. Keep these paths, the entry points and the generated artifact recipe together when renaming files. The build also writes `site/tables.wasm` for independent byte comparison.
- Check the target account in `psibase.json`. Replace the sample artwork, listing and terms before publishing.

## Design for Home

Home shows the network, app icon, app name and signed-in Psibase account around the app frame. Start with the current task and its controls. Use a descriptive page heading and keep the document title and App Store artwork. Keep identities that clarify a decision, such as the recipient in a payment review.

## Store artwork and listing

| File | Before submitting |
| --- | --- |
| `appstore/profile.json` | Choose a name of 1–40 bytes, a summary of at most 100 bytes and a category. Only add `links.source` for a real HTTPS repository URL. |
| `appstore/listing.md` | Describe what people can do in simple Markdown, without raw HTML or embedded images. |
| `appstore/terms.md` | Explain data retention, permissions and limits. Keep each Markdown file under 32 KiB. |
| `appstore/icon.svg` | Fill the 120 × 120 canvas. Keep the symbol inside the central 72 × 72 area. The store masks corners. Limit the file to 3,072 bytes. |
| `appstore/banner.svg` | Use a 1200 × 500 canvas with room at left for the title. Limit the file to 6,144 bytes. |
| `appstore/screenshots/screenshot-1.jpg` | Replace this capture after changing the interface. Provide one to six screenshots numbered from 1 without gaps. Use JPG, PNG or WebP, at most 262,144 bytes each. |

Use one resolution for all screenshots, either 750 × 1334 for mobile or 1280 × 800 for desktop. Keep SVGs drawing-only, with no script, text, external references or embedded images. Credit third-party artwork.

## Repeat a release build

Use **Release ZIP**, then **Verify** in PsiDE. Every release includes the full project under `source/`. Check for private data before sharing. Git history is optional. Keep the SDK lock with your source.

To run the same build in a terminal, use Node 22.13+ and a matching clpsi. Set `PSIDE` to the absolute path of your trusted SDK. From this project directory, choose a new output directory.

```sh
node --test tests/*.test.mjs
clpsi pside build . --sdk "$PSIDE" --out ../__ACCOUNT__-release
clpsi pside verify ../__ACCOUNT__-release --sdk "$PSIDE" --report json
```

## Publish from Home

Open PsiDE in Home, select **Deploy** and confirm the app account. The first time, Files suggests enough storage for about three similar releases. You can adjust the amount. PsiDE keeps earlier releases in your Files folder. To increase the allowance later, open **Files → Apps → PsiDE**.

Check the folder, content ID, app name, summary and category on the App Store approval page. **Publish and list** activates the site and creates or updates its public listing in one transaction. The site includes the complete source snapshot. Remove secrets before publishing.
