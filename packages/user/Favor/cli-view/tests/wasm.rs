//! THE BUILT VIEW LOADS: `cli/cli.wasm`, as the build puts it beside the
//! plugin (`../client-plugin/dist/cli/cli.wasm`), imports what the host of
//! a view gives and nothing else: `psi.send`, `psi.log`, `psi.now_ms`. A
//! view that imports anything more is refused when it is opened (`clpsi`,
//! and the web terminal). A dependency that links `psibase` into a view
//! does exactly that, and nothing else in this crate's tests would say so.
//!
//! The file is the build's. WHERE THERE IS NONE THE TEST FAILS, and says
//! how the view is built: a test that is green with nothing to read holds
//! nothing. So the view is built before this crate's tests are run (the
//! CMake target `ClientPlugins`, or the two commands the failure says).
//! The test reads the file that is there: it does not build it, and does
//! not know whether it was built from the sources as they are now.

use std::path::Path;

fn leb(bytes: &[u8], at: &mut usize) -> u64 {
    let (mut value, mut shift) = (0u64, 0);
    loop {
        let byte = bytes[*at];
        *at += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return value;
        }
        shift += 7;
    }
}

fn name(bytes: &[u8], at: &mut usize) -> String {
    let len = leb(bytes, at) as usize;
    let text = String::from_utf8(bytes[*at..*at + len].to_vec()).expect("a name");
    *at += len;
    text
}

fn limits(bytes: &[u8], at: &mut usize) {
    let flags = bytes[*at];
    *at += 1;
    leb(bytes, at);
    if flags & 1 != 0 {
        leb(bytes, at);
    }
}

/// The imports of a module: `module.name` for each.
fn imports(wasm: &[u8]) -> Vec<String> {
    assert_eq!(&wasm[..8], b"\0asm\x01\0\0\0", "a core wasm module");
    let (mut at, mut found) = (8, Vec::new());
    while at < wasm.len() {
        let id = wasm[at];
        at += 1;
        let size = leb(wasm, &mut at) as usize;
        if id == 2 {
            let mut p = at;
            for _ in 0..leb(wasm, &mut p) {
                let (module, field) = (name(wasm, &mut p), name(wasm, &mut p));
                let kind = wasm[p];
                p += 1;
                match kind {
                    // A function: its type.
                    0 => {
                        leb(wasm, &mut p);
                    }
                    // A table: what it holds, and its limits.
                    1 => {
                        p += 1;
                        limits(wasm, &mut p);
                    }
                    2 => limits(wasm, &mut p),
                    // A global: its type, and whether it changes.
                    3 => p += 2,
                    // A tag: its attribute and its type.
                    4 => {
                        p += 1;
                        leb(wasm, &mut p);
                    }
                    other => panic!("an import of kind {other}"),
                }
                found.push(format!("{module}.{field}"));
            }
        }
        at += size;
    }
    found
}

#[test]
fn the_built_view_imports_what_its_host_gives_and_nothing_else() {
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../client-plugin/dist/cli/cli.wasm");
    let wasm = std::fs::read(&built).unwrap_or_else(|why| {
        panic!(
            "no built view at {} ({why}): there is nothing to hold. Build the view first \
             (the CMake target ClientPlugins, or from packages/user):\n  \
             cargo build -r --target wasm32-unknown-unknown -p favor-cli-view\n  \
             mkdir -p Favor/client-plugin/dist/cli\n  \
             cp $CARGO_TARGET_DIR/wasm32-unknown-unknown/release/favor_cli_view.wasm \
             Favor/client-plugin/dist/cli/cli.wasm",
            built.display()
        )
    });
    let more: Vec<String> = imports(&wasm)
        .into_iter()
        .filter(|import| !["psi.send", "psi.log", "psi.now_ms"].contains(&import.as_str()))
        .collect();
    assert!(
        more.is_empty(),
        "the built view imports what no host of a view gives, and so does not load: {more:?}"
    );
}

#[test]
fn the_reader_of_imports_reads_them() {
    // (type (func)) (import "psi" "send" (func (type 0))) (import "env" "more" (memory 1))
    let module = [
        b"\0asm\x01\0\0\0".as_slice(),
        &[1, 4, 1, 0x60, 0, 0],
        &[2, 20, 2],
        &[3],
        b"psi",
        &[4],
        b"send",
        &[0, 0],
        &[3],
        b"env",
        &[4],
        b"more",
        &[2, 0, 1],
    ]
    .concat();
    assert_eq!(imports(&module), ["psi.send", "env.more"]);
}
