//! A toolchain and a psibase tree that are small and made by the test:
//! what tests/library.rs and tests/cpp_build.rs build with, so that no
//! compiler is run by them and none is looked for.
//!
//! The toolchain's compilers are one small script that writes down who
//! it was and the source it was given, and its `llvm-ar` keeps a library
//! as lines of text, a member a line. The tree's kit has four libraries.

#![allow(dead_code)]

use app_build::kit;
use app_build::library::{plan, version_of, Plan};
use std::fs;
use std::path::{Path, PathBuf};

/// A library of two sources that is given the kit's headers, one more
/// such, one that is given nothing, and one that is a changed copy of a
/// library of the toolchain.
pub const KIT: &str = "\
headers = [\"lib/include\"]
services = [\"services/one/include\"]

[psio]
folder = \"psio\"
commit = \"0123456789abcdef0123456789abcdef01234567\"
headers = [\"include\"]

[boost]
version = \"1.81\"

[[library]]
name = \"one\"
headers = true
defines = [\"TOLD\"]
sources = [\"lib/src/a.cpp\", \"lib/src/b.c\"]

[[library]]
name = \"two\"
headers = true
sources = [\"two/t.cpp\"]

[[library]]
name = \"plain\"
sources = [\"plain/p.cpp\"]

[[library]]
name = \"c-changed\"
changes = \"libc.a\"
without = \"dlmalloc.o\"
sources = [\"other/m.cpp\"]
";

pub const SOURCES: [&str; 5] = [
    "lib/src/a.cpp",
    "lib/src/b.c",
    "two/t.cpp",
    "plain/p.cpp",
    "other/m.cpp",
];

/// Both compilers. Asked for its version it says what the file `says`
/// holds. Given a source (`-c`) it notes it in `compiled.log` and writes,
/// to the file after `-o`, its own name and the source's text. Given
/// none it links: the word `linked:` and each object it was given.
pub const COMPILER: &str = "#!/bin/sh
here=$(dirname \"$0\")
if [ \"$1\" = --version ]; then cat \"$here/../says\"; exit 0; fi
out=
src=
prev=
for word in \"$@\"; do
  [ \"$prev\" = -o ] && out=$word
  [ \"$prev\" = -c ] && src=$word
  prev=$word
done
if [ -z \"$src\" ]; then
  { echo linked:; for word in \"$@\"; do case $word in *.o) cat \"$word\" ;; esac; done; } > \"$out\"
  exit 0
fi
echo \"$src\" >> \"$here/../compiled.log\"
if grep -q 'DOES NOT COMPILE' \"$src\"; then echo \"$src:1:1: error: no\" >&2; exit 1; fi
if grep -q 'LEAVES NOTHING' \"$src\"; then exit 0; fi
{ echo \"by $(basename \"$0\")\"; cat \"$src\"; } > \"$out\"
";

/// A library is a text file here: a line for each member, its name and
/// what it holds. `t` lists the names, `d` takes the first member of a
/// name out, `rcs` and `rs` put files in.
pub const ARCHIVER: &str = "#!/bin/sh
op=$1; lib=$2; shift 2
case $op in
t) cut -d' ' -f1 \"$lib\" ;;
d) awk -v gone=\"$1\" '!done && $1 == gone { done = 1; next } { print }' \"$lib\" > \"$lib.tmp\" &&
   mv \"$lib.tmp\" \"$lib\" ;;
rcs|rs) for file in \"$@\"; do
     echo \"$(basename \"$file\") $(tr '\\n' '|' < \"$file\")\" >> \"$lib\"
   done ;;
*) echo \"llvm-ar: $op?\" >&2; exit 2 ;;
esac
";

pub const LIBC: &str = "toolchain/share/wasi-sysroot/lib/wasm32-wasip1/libc.a";

/// Everything one test builds with, in a folder of its own: `tree`,
/// `boost`, `toolchain`, and the place of the `cache`.
pub struct Set(pub PathBuf);

impl Set {
    pub fn new(name: &str) -> Set {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("library-{name}"));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap();
        }
        // (the paths are words of commands: as the system names them)
        fs::create_dir_all(&dir).unwrap();
        let set = Set(dir.canonicalize().unwrap());
        for (path, text) in [
            ("tree/libraries/psibase/kit.toml", KIT),
            ("tree/lib/include/one.hpp", "// one\n"),
            ("tree/services/one/include/services/One.hpp", "// One\n"),
            ("tree/psio/include/psio/x.hpp", "// x\n"),
            ("tree/lib/src/a.cpp", "// a\n"),
            ("tree/lib/src/a.hpp", "// beside a\n"),
            ("tree/lib/src/b.c", "// b\n"),
            ("tree/two/t.cpp", "// t\n"),
            ("tree/plain/p.cpp", "// p\n"),
            ("tree/other/m.cpp", "// m\n"),
            (
                "boost/boost/version.hpp",
                "#define BOOST_LIB_VERSION \"1_81\"\n",
            ),
            ("boost/boost/any.hpp", "// any\n"),
            ("toolchain/says", "clang version 1 (made for a test)\n"),
            ("toolchain/VERSION", "1.0\n"),
            (LIBC, "dlmalloc.o theirs\nmemcpy.o theirs\n"),
        ] {
            set.write(path, text);
        }
        for (program, text) in [
            ("clang++", COMPILER),
            ("clang", COMPILER),
            ("llvm-ar", ARCHIVER),
        ] {
            use std::os::unix::fs::PermissionsExt;
            let path = format!("toolchain/bin/{program}");
            set.write(&path, text);
            fs::set_permissions(set.at(&path), fs::Permissions::from_mode(0o755)).unwrap();
        }
        set
    }

    pub fn at(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }

    pub fn write(&self, path: &str, text: &str) {
        let path = self.at(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub fn read(&self, path: &str) -> String {
        fs::read_to_string(self.at(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    pub fn planned(&self) -> Result<Plan, String> {
        let (tree, toolchain) = (self.at("tree"), self.at("toolchain"));
        plan(
            &tree,
            &kit::read(&tree)?,
            &self.at("boost"),
            &toolchain,
            &version_of(&toolchain)?,
            &self.at("cache"),
        )
    }

    pub fn plan(&self) -> Plan {
        self.planned().unwrap_or_else(|said| panic!("{said}"))
    }

    /// The words of `text`, with this set's folders where `<tree>`,
    /// `<boost>`, `<toolchain>` and `<cache>` are written.
    pub fn words(&self, text: &str) -> Vec<String> {
        text.split_whitespace()
            .map(|word| {
                ["tree", "boost", "toolchain", "cache"].iter().fold(
                    word.to_string(),
                    |word, folder| {
                        word.replace(
                            &format!("<{folder}>"),
                            &self.at(folder).display().to_string(),
                        )
                    },
                )
            })
            .collect()
    }

    /// The sources the compilers were given, in the order they were run.
    pub fn compiled(&self) -> Vec<String> {
        let tree = format!("{}/", self.at("tree").display());
        match fs::read_to_string(self.at("toolchain/compiled.log")) {
            Ok(log) => log.lines().map(|line| line.replace(&tree, "")).collect(),
            Err(_) => Vec::new(),
        }
    }
}

/// An optimiser: asked for its version it says what the file `says`
/// beside it holds; else it writes `optimised:` and the module it was
/// given to the file after `-o`.
pub const OPTIMISER: &str = "#!/bin/sh
here=$(dirname \"$0\")
if [ \"$1\" = --version ]; then cat \"$here/says\"; exit 0; fi
in=
out=
prev=
for word in \"$@\"; do
  case $word in
  -*) ;;
  *) if [ \"$prev\" = -o ]; then out=$word; else in=$word; fi ;;
  esac
  prev=$word
done
{ echo optimised:; cat \"$in\"; } > \"$out\"
";

pub fn git(folder: &Path, args: &[&str]) -> String {
    let said = std::process::Command::new("git")
        .arg("-C")
        .arg(folder)
        .args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        said.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&said.stderr)
    );
    String::from_utf8_lossy(&said.stdout).trim().to_string()
}

/// What a whole build needs besides.
impl Set {
    /// The tree's PSIO becomes a repository, and the kit pins the commit
    /// that is checked out.
    pub fn pin_psio(&self) {
        let psio = self.at("tree/psio");
        git(&psio, &["init", "--quiet"]);
        git(&psio, &["add", "."]);
        git(&psio, &["commit", "--quiet", "-m", "one"]);
        let pin = git(&psio, &["rev-parse", "HEAD"]);
        self.write(
            "tree/libraries/psibase/kit.toml",
            &KIT.replace("0123456789abcdef0123456789abcdef01234567", &pin),
        );
    }

    /// An optimiser that says `says` of its version: the program.
    pub fn optimiser(&self, says: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        self.write("binaryen/bin/says", says);
        self.write("binaryen/bin/wasm-opt", OPTIMISER);
        let program = self.at("binaryen/bin/wasm-opt");
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        program
    }

    /// A project of one C++ service of one source, `text`: its folder.
    pub fn project(&self, text: &str) -> PathBuf {
        self.write(
            "project/app.toml",
            "account = \"x\"\n[service]\nsource = \"src\"\n",
        );
        self.write("project/src/x.cpp", text);
        self.at("project")
    }
}

impl Drop for Set {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The names in a folder, in order; none where there is no folder.
pub fn names(folder: &Path) -> Vec<String> {
    let mut all: Vec<String> = match fs::read_dir(folder) {
        Ok(entries) => entries
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect(),
        Err(_) => Vec::new(),
    };
    all.sort();
    all
}

pub fn is_a_key(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}
