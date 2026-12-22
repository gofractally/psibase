# One page of memory

Aim to fit an action service's stack, constants and heap in one 64 KiB page. Some services need more, but the target keeps services small and inputs bounded. Query services and plugins are exempt.

- **Bound every input.** State a maximum for each string, list and blob argument. Check it before allocating anything based on that argument.
- **Size the largest action.** Add the size of its packed arguments to the sizes of all packed calls it makes while holding those arguments.
- **Keep large data out.** Forwarding a blob holds it in memory twice. Have the caller send the blob directly to the service that stores it. Accept a hash or path instead.
- **Never collect tables.** Process one row at a time through an index. Give each loop over rows an explicit bound or split the work across actions.
- **Keep constants small.** Error text takes space in the page, and formatting macros pull in extra code. Use short, fixed messages. Do not format amounts or compose prose for memos and events.
- **Keep the stack shallow.** Never recurse. Do not use large arrays or records by value.

Some Rust system services configure one initial page and a 16 KiB stack. App packages lack this setting. Ask before adding linker flags to an app package.

## Report

Inspect the action service's wasm with `wasm-objdump -x -j Memory`, `-j Data` and `-j Global`. Report:

- declared memory;
- where the constants end;
- stack size;
- the largest action's size, calculated above.

If the service does not fit in one page, name the input or feature that prevents it.
