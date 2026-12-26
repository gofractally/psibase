# Debug Rust and C++ in PsiDE

## Try it with Tickets

1. Open the bundled Tickets project. Choose the Rust or C++ implementation. Open `services/tickets.rs` or `services/tickets.cpp` from Application View.
2. Open **Debug**. Search the code for `sale <= starts`. Click its line number or press F9 with the cursor on that line. The initial run uses the sample event and the disposable Alice account. You can edit the plugin arguments or replace the call with test-chain steps.
3. Press F5. The first run builds the project and a debug copy of the selected target. Once the source line is highlighted, compare `capacity` with your input. Select another frame under **Call stack** to see that caller’s source and variables.
4. Step forward, step back through the recording or continue to the receipt. Editing the draft ends the session. Start again to debug the revised code.

For a quicker first run, create a Rust or C++ project and debug its exported `tables` function with arguments `[13,6]`. The expected return value is 3. Use JSON strings like `"42n"` for 64-bit integer arguments.

| Action | Key |
| --- | --- |
| Toggle a breakpoint | F9 |
| Start or continue to a breakpoint | F5 |
| Step over | F10 |
| Step into | F11 |
| Step out | Shift + F11 |
| Step back in a recorded scenario | Shift + F10 |
| Stop the worker | Shift + F5 |

A source line may have no instruction. The breakpoint then resolves to the next mapped statement in that file. Breakpoints are stored per project in this browser. The stack shows mapped project functions. SDK internals and unmapped or inlined frames may be absent. The variables pane uses compiler metadata for arguments, locals, primitive values, pointers, Rust strings and the pinned C++ standard library’s strings and selected fields. Unsupported expressions and unavailable locations stay unavailable. It does not run arbitrary expressions or modify memory.

## What a stop means

- **Wasm · live debugging** suspends the selected standalone function in a dedicated worker when the browser supports WebAssembly stack switching.
- **Wasm · deterministic replay** restarts an isolated standalone call and advances to the requested stop. This is used by other engines, including the CLI where stack switching is unavailable.
- **Test chain · execution trace** runs the selected service, query, verifier or client plugin with the project's other compiled components in a new sandbox. It records the requested steps after initial balances, sample events and sign-in. A stop displays the state before the source statement. Inspection cannot change the already executed transaction. The playground and live network are separate. Shorten scripts that exceed 12,000 mapped stops. A transaction that requires approval needs a matching approval step to execute the service.

Only code built for this run receives instrumentation. The debug worker uses DWARF 4, the compiler's Wasm locations and an isolated host hook. The extra build and the trace stay out of packages, Git and the release cache. Verify rebuilds production output. Frontend JavaScript still uses the app console and browser developer tools.

## Repeat a session from the CLI or assistant

The agent can use `debug` on its draft, inspect a specific frame or variable and rerun after an edit. The selected provider may receive source, stack and variable excerpts. The debugger cannot access a signed-in production session. A model cannot invoke the debugger until the local tool dispatcher accepts its request.

For a C++ starter named `examples`, save this in `tests/debug.json` under the project.

```json
[
  {"action":"launch","path":"services/examples.cpp","method":"tables","args":[13,6],"breakpoints":[{"path":"services/examples.cpp","line":4}]},
  {"action":"inspect","frame":0,"name":"guests","assert":{"locals":[{"value":"13"}]}},
  {"action":"stepOver"},
  {"action":"continue","assert":{"state":"finished","result":3}},
  {"action":"stop"}
]
```

From a prepared kit, run the following commands. The last two exercise nested functions in both languages and the same Tickets breakpoint in both implementations.

```sh
./bin/clpsi pside agent --sdk "$PWD" --project /path/to/examples --tool debug --path tests/debug.json
CLPSI="$PWD/bin/clpsi" node test/debug-panel-browser.mjs
node test/debug-tickets.mjs
```

The browser test needs Playwright Core and the browsers installed. See [the SDK build notes](debug-tools/README.md) to rebuild the debug helpers.
