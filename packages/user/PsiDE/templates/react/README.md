# __ACCOUNT__

Open this folder in PsiDE and choose Build. Try the checklist, then change the steps in `src/main.tsx` and rebuild. The starter uses React and CSS from the prepared web SDK. It requires no application service.

## Make it your own

1. Edit `src/main.tsx`, `src/style.css` and the page title in `index.html`.
2. Set the target account in `release/psibase.json`. Keep the policy there in sync with `release/site/_csp`.
3. Replace the example profile, listing, icon and terms under `release/`. Include screenshots of your actual app before submitting it.
4. Check the project with `node --test test/project.test.mjs`. Commit the source and build that exact revision before publishing.

PsiDE reads `pside.json` to find the entry point. Everything under `release/` is public in a deployed build. Keep credentials outside this project.
