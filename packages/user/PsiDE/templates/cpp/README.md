# __ACCOUNT__

Open this project in PsiDE and choose Build. The table planner starts with 37 guests at tables for eight. You need five tables and have three seats left. Switch to tables for six to see seven tables and five spare seats.

## How it works

PsiDE compiles the standalone C++ function in `src/check.cpp` to WebAssembly. The React page imports its exports from `pside:wasm` and calls `wasm.tables(guests, seats)`. The C++ source uses no standard library or system headers. This template needs no service or external packages.

## Make it your own

1. Change the table sizes in `src/main.tsx` or the calculation in `src/check.cpp`. If you rename the exported function, update the call in React too.
2. Edit `src/style.css` and the title in `index.html`. Keep the file names in `pside.json` in sync with your entry points.
3. Set the target account in `release/psibase.json`. Keep its policy in sync with `release/site/_csp` so the browser can load the Wasm module.
4. Replace the profile, listing, icon and terms under `release/`. Include screenshots of your app before submitting it. Everything under `release/` is public. Keep credentials outside the project.
5. Run `node --test test/project.test.mjs`. Build the app and test the preview. With eight seats per table, 40 guests fill five tables and 41 guests need six. Commit the source and build that exact revision before publishing.
