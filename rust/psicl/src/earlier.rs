//! The variables of the program's earlier name: while one is set, psicl
//! does not start.
//!
//! A script written for the earlier name keeps its run in a folder of its
//! own by these, keeps a browser from being opened, keeps a passphrase out
//! of the system's store. Nothing reads them: not heard, such a run goes
//! on in the person's own folder, with the person's own keys. So the
//! program says of each the name it has now and ends, before it finds its
//! home, opens a log, or reads or makes anything. No value of theirs is
//! read and none is taken for a present one: the names are told, never
//! used.

/// How a variable's name began under the earlier name.
const EARLIER: &str = "CLPSI_";

/// How it begins now.
const NOW: &str = "PSICL_";

/// What is said of those of `names` that begin the earlier way: a sentence
/// a name, in the order of the names. Empty: the program starts.
///
/// THE NAME IT HAS NOW is the earlier one with its beginning turned.
/// Nothing is looked up, so a name only a script reads is told as one the
/// program reads is, and there is no list here to go stale. A name that
/// holds the earlier word further in, or is the word with nothing after
/// it, is somebody else's and is not told.
fn said_of<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut earlier: Vec<&str> = names
        .into_iter()
        .filter(|name| name.starts_with(EARLIER))
        .collect();
    earlier.sort_unstable();
    earlier
        .into_iter()
        .map(|name| {
            format!(
                "psicl: {name} is set, and its name is {} now. Rename it, or unset it.",
                name.replacen(EARLIER, NOW, 1)
            )
        })
        .collect()
}

/// THE FIRST THING `main` DOES. While the environment holds a name of the
/// earlier form: the sentences on the error stream, nothing else printed,
/// nothing made, and the run ends with code 2. The vault's process and
/// the broker's are this program started again with its environment, so
/// each of them passes here as well.
pub fn end_the_run_if_set() {
    let names: Vec<String> = std::env::vars_os()
        .map(|(name, _)| name.to_string_lossy().into_owned())
        .collect();
    let said = said_of(names.iter().map(String::as_str));
    if said.is_empty() {
        return;
    }
    for sentence in &said {
        eprintln!("{sentence}");
    }
    std::process::exit(2);
}

#[cfg(test)]
mod tests {
    use super::said_of;

    /// NO SUCH NAME, NOTHING SAID: what a person's shell holds, and the
    /// program's own names as they are now, are no reason to end. THE
    /// FAULT: the two beginnings exchanged, which ends every run that
    /// names its home.
    #[test]
    fn with_no_earlier_name_set_nothing_is_said() {
        assert_eq!(
            said_of(["HOME", "PATH", "PSICL_HOME", "PSICL_NODE"]),
            Vec::<String>::new()
        );
    }

    /// ONE, WHICH THE PROGRAM READS UNDER ITS PRESENT NAME: the sentence
    /// names it and the name it has now. THE FAULT: the sentence says the
    /// earlier name twice (the beginning not turned).
    #[test]
    fn one_earlier_name_is_told_with_the_name_it_has_now() {
        assert_eq!(
            said_of(["HOME", "CLPSI_HOME", "PATH"]),
            ["psicl: CLPSI_HOME is set, and its name is PSICL_HOME now. Rename it, or unset it."]
        );
    }

    /// ONE THAT ONLY SCRIPTS READ is told in the same form: the program
    /// knows no list of names. THE FAULT: only the names the program
    /// itself reads are heard, and a script's own passes in silence.
    #[test]
    fn a_name_only_scripts_read_is_told_in_the_same_form() {
        assert_eq!(
            said_of(["CLPSI_NODE"]),
            ["psicl: CLPSI_NODE is set, and its name is PSICL_NODE now. Rename it, or unset it."]
        );
    }

    /// SEVERAL: A SENTENCE EACH, IN THE ORDER OF THE NAMES, whatever order
    /// the environment gives them in, with the others' names between. THE
    /// FAULT: the environment's order kept (or only the first one told).
    #[test]
    fn several_are_told_a_sentence_each_in_the_order_of_their_names() {
        assert_eq!(
            said_of(["CLPSI_PASSPHRASE", "PATH", "CLPSI_NODE", "HOME", "CLPSI_HOME"]),
            [
                "psicl: CLPSI_HOME is set, and its name is PSICL_HOME now. Rename it, or unset it.",
                "psicl: CLPSI_NODE is set, and its name is PSICL_NODE now. Rename it, or unset it.",
                "psicl: CLPSI_PASSPHRASE is set, and its name is PSICL_PASSPHRASE now. Rename it, or unset it.",
            ]
        );
    }

    /// A NAME THAT ONLY HOLDS THE WORD, further in, is somebody else's
    /// variable. THE FAULT: the word looked for anywhere in the name.
    #[test]
    fn a_name_that_holds_the_earlier_word_further_in_is_not_one() {
        assert_eq!(said_of(["MY_CLPSI_HOME"]), Vec::<String>::new());
    }

    /// THE WORD WITH NOTHING AFTER IT is no variable of the program's. THE
    /// FAULT: the beginning taken without its underscore.
    #[test]
    fn the_earlier_word_alone_is_not_one() {
        assert_eq!(said_of(["CLPSI"]), Vec::<String>::new());
    }
}
