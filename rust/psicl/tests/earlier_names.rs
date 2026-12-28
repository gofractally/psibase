//! psicl does not start while a variable of its earlier name is set, shown
//! on the real program.
//!
//! The run here is the program itself, told to sign out, in an environment
//! of two names: a person's folder (`HOME`) and a home named the earlier
//! way, both folders of this test's. Signing out is the plainest command
//! that writes into the home it finds, and asks nobody and no node. The
//! earlier name is not heard as a home, so a run that went on would write
//! its session into the person's folder. What is held is that it does not
//! go on.
//!
//! What it does NOT show: which names are told and in which order
//! (`earlier::tests` holds the rule), and the vault's and the broker's
//! processes (each is this program started again, and passes the same
//! first line of `main`).
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const PSICL: &str = env!("CARGO_BIN_EXE_psicl");

/// The two folders of the run, made by the test. What a faulty program
/// wrote into them is taken away file by file when the test ends, however
/// it ends; nothing is removed by a tree.
struct Folders {
    run: PathBuf,
    person: PathBuf,
    earlier: PathBuf,
}

impl Folders {
    fn made() -> Folders {
        let run = PathBuf::from(format!("/tmp/psicl-en-{}", std::process::id()));
        let folders = Folders {
            person: run.join("person"),
            earlier: run.join("earlier"),
            run,
        };
        std::fs::create_dir_all(&folders.person).unwrap();
        std::fs::create_dir_all(&folders.earlier).unwrap();
        folders
    }
}

impl Drop for Folders {
    fn drop(&mut self) {
        let own = self.person.join(".psicl");
        for home in [&own, &self.earlier] {
            for name in ["session.json", "session.tmp"] {
                let _ = std::fs::remove_file(home.join(name));
            }
        }
        for folder in [&own, &self.person, &self.earlier, &self.run] {
            let _ = std::fs::remove_dir(folder);
        }
    }
}

/// The names of what a folder holds, in their order.
fn held_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// WHILE A VARIABLE OF THE EARLIER NAME IS SET THE PROGRAM DOES NOT START:
/// the run ends with code 2, says the one sentence on its error stream,
/// prints nothing, and has made nothing in the person's folder, where it
/// would have gone on. THE FAULT: `main` goes on without asking (the call
/// taken out of it): the run signs out in the person's own folder, writes
/// a session there, says nothing and ends with 0.
#[test]
fn with_a_home_named_the_earlier_way_the_run_ends_before_anything_is_made() {
    let folders = Folders::made();
    let run = Command::new(PSICL)
        .arg("logout")
        .env_clear()
        .env("HOME", &folders.person)
        .env("CLPSI_HOME", &folders.earlier)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(
        (
            run.status.code(),
            String::from_utf8_lossy(&run.stdout).into_owned(),
            String::from_utf8_lossy(&run.stderr).into_owned(),
            held_in(&folders.person),
        ),
        (
            Some(2),
            String::new(),
            "psicl: CLPSI_HOME is set, and its name is PSICL_HOME now. Rename it, or unset it.\n"
                .to_string(),
            Vec::<String>::new(),
        )
    );
}
