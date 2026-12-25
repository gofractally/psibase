# __ACCOUNT__

Open this folder in PsiDE with its Rust SDK installed and choose Build. The slider and buttons pass guest counts and table sizes to Rust. Try 21 guests at tables of six. You should see four tables and three spare seats. Then try 24 guests to fill every seat.

## Make it your own

1. Edit the exported function in `src/check.rs`. PsiDE compiles one Rust 2021 `#![no_std]` source file to a self-contained Wasm module. It needs no Cargo project or network service.
2. Call your export through `wasm` in `src/main.tsx`. Customize the layout in `src/style.css` and title in `index.html`.
3. Check the target account in `release/psibase.json`. Keep its content policy and `release/site/_csp` in sync. The Wasm module needs the `'wasm-unsafe-eval'` permission.
4. Replace the profile, listing, icon and terms under `release/`. Add screenshots of your finished app. All release files are public.
5. Run `node --test test/project.test.mjs` to check the project files. Commit your source and build that revision before publishing.
