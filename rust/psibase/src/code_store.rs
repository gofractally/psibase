use std::path::PathBuf;

/// CODE OF MODULES KEPT IN A FOLDER from one run to the next: a file for
/// each module, named by the module's SHA-256 and by what makes its code
/// ([`crate::code_compressor`]).
///
/// A file is taken only if it inflates to the module, so a file cut
/// short, damaged or put there for another module costs a compression and
/// no more. A file that passed is not written again: a good file is never
/// cut under another program that reads it. A file is written under its
/// own name and none is renamed or removed, which is all that a test
/// module's runner lets it do.
#[derive(Clone)]
pub(crate) struct CodeStore {
    folder: PathBuf,
}

impl CodeStore {
    #[cfg(any(target_family = "wasm", test))]
    pub(crate) fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// The code of `module`, whose SHA-256 is `hash`: the kept file's, or
    /// made by `compress` and kept.
    pub(crate) fn code_of(
        &self,
        module: &[u8],
        hash: &[u8; 32],
        compress: fn(&[u8]) -> Vec<u8>,
    ) -> Vec<u8> {
        let hash: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
        let file = self
            .folder
            .join(format!("{hash}-{}", crate::code_compressor(module.len())));
        let kept = || {
            let code = std::fs::read(&file).ok()?;
            let inflated = crate::inflate_code(&code, module.len() as u64).ok()?;
            (inflated == module).then_some(code)
        };
        if let Some(code) = kept() {
            return code;
        }
        let code = compress(module);
        if kept().is_none() {
            let _ = std::fs::write(&file, &code);
        }
        code
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::cell::Cell;
    use std::path::Path;

    thread_local! {
        static COMPRESSED: Cell<usize> = const { Cell::new(0) };
    }

    fn counted(module: &[u8]) -> Vec<u8> {
        COMPRESSED.with(|count| count.set(count.get() + 1));
        crate::compress_code(module)
    }

    fn module(step: usize) -> Vec<u8> {
        (0..5_000usize)
            .map(|i| (i * step + i / 300) as u8)
            .collect()
    }

    fn hash(module: &[u8]) -> [u8; 32] {
        Sha256::digest(module).into()
    }

    /// The store's code of `module`, and how often it compressed for it.
    fn asked(store: &CodeStore, module: &[u8]) -> (Vec<u8>, usize) {
        let before = COMPRESSED.with(Cell::get);
        let code = store.code_of(module, &hash(module), counted);
        (code, COMPRESSED.with(Cell::get) - before)
    }

    fn files(folder: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect()
    }

    /// (The faults: a second compression of a module that is kept; a file
    /// that another build's compressor would name the same; a good file
    /// written again, under another program that reads it.)
    #[test]
    fn a_kept_file_is_taken_as_it_is() {
        let folder = tempfile::tempdir().unwrap();
        let store = CodeStore::new(folder.path().to_path_buf());
        let module = module(7);
        let published = crate::compress_code(&module);

        assert_eq!(asked(&store, &module), (published.clone(), 1));
        let hex: String = hash(&module).iter().map(|b| format!("{b:02x}")).collect();
        let file = folder
            .path()
            .join(format!("{hex}-{}", crate::code_compressor(module.len())));
        assert_eq!(files(folder.path()), [file.clone()]);
        assert_eq!(std::fs::read(&file).unwrap(), published);
        assert_eq!(asked(&store, &module), (published, 0));

        let other_code_of_it = crate::code_not_compressed(&module);
        std::fs::write(&file, &other_code_of_it).unwrap();
        assert_eq!(asked(&store, &module), (other_code_of_it.clone(), 0));
        assert_eq!(std::fs::read(&file).unwrap(), other_code_of_it);
    }

    /// (The faults: a file taken for its name alone, or for inflating to
    /// the module's length; a file that stays wrong.)
    #[test]
    fn a_file_that_is_not_code_of_the_module_is_made_again() {
        let folder = tempfile::tempdir().unwrap();
        let store = CodeStore::new(folder.path().to_path_buf());
        let module = module(7);
        let published = crate::compress_code(&module);
        asked(&store, &module);
        let file = files(folder.path()).remove(0);

        let cut_short = published[..published.len() / 2].to_vec();
        let mut damaged = published.clone();
        damaged[published.len() / 2] ^= 0x55;
        let of_another_module = crate::compress_code(&self::module(11));
        for wrong in [Vec::new(), cut_short, damaged, of_another_module] {
            std::fs::write(&file, &wrong).unwrap();
            assert_eq!(asked(&store, &module), (published.clone(), 1));
            assert_eq!(std::fs::read(&file).unwrap(), published);
        }
    }

    /// A test module cannot make the folder: without it the code is made
    /// as it is without a store.
    #[test]
    fn a_folder_that_is_not_there_is_not_made() {
        let folder = tempfile::tempdir().unwrap();
        let missing = folder.path().join("store");
        let store = CodeStore::new(missing.clone());
        let module = module(7);
        for _ in 0..2 {
            assert_eq!(asked(&store, &module), (crate::compress_code(&module), 1));
        }
        assert!(!missing.exists());
    }
}
