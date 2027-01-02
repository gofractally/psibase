//! What a host function costs an index service, in gas, and which host
//! functions an index service may call at all (INDEX-THREADS.md, "Limits").
//!
//! The engine counts one gas for a call to a host function, whatever the
//! host then does. So that an event's stated gas bounds its time, the node
//! takes more: a fixed amount for the call and an amount for each byte the
//! call reads or writes. The amounts are the same on every node: they
//! decide which events fail. They are consensus, and they are all here.
//!
//! On the thread of the services that cannot fail nothing is counted, and
//! the same functions are refused.

/// For any host function an index service may call: what the call costs
/// besides its bytes.
pub const HOST_CALL: u64 = 500;
/// For a call that reads or writes the database (`kvPut`, `kvRemove`,
/// `kvGet`, `kvGreaterEqual`, `kvLessThan`, `kvMax`): in place of
/// [`HOST_CALL`].
pub const DATABASE_CALL: u64 = 5_000;
/// For each byte of a key or a value that a database call is given or
/// finds, and for each byte any other call copies in or out.
pub const HOST_BYTE: u64 = 1;
/// For each byte `sha256` is given, in place of [`HOST_BYTE`]: a byte
/// hashed takes far longer than a byte copied (measured, 2026-12-09:
/// 0.31 ns with the processor's SHA instructions, 1.7 ns without, on an
/// Apple M5 Max). At 20 a gas is 0.016 ns with the instructions and
/// 0.083 ns without: both inside what a gas is worth in the other host
/// calls (0.010 to 0.083 ns).
pub const SHA256_BYTE: u64 = 20;
/// For each row a `kvScan` returns (proposed).
pub const SCAN_ROW: u64 = 1_000;
/// For each row a `kvRemoveRange` removes (proposed).
pub const REMOVE_ROW: u64 = 2_500;

/// What an index service's call of a host function is held to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// The call fails, and with it the event.
    Refused,
    /// This much gas, and [`HOST_BYTE`] for each of its bytes.
    Charged(u64),
}

/// The rule for every host function, by the name a module imports it by.
/// A name that is not here is refused.
pub const RULES: &[(&str, Rule)] = &[
    // What the event was given, and what it leaves
    ("getResult", Rule::Charged(HOST_CALL)),
    ("setRetval", Rule::Charged(HOST_CALL)),
    ("writeConsole", Rule::Charged(HOST_CALL)),
    ("abortMessage", Rule::Charged(0)),
    // Its own database: the two handles it starts with, of its thread's
    // `events` database (0 its own rows, 1 its family's rows to read),
    // and what `kvOpenAt` opens beneath them. No call gives it a handle,
    // so `importHandles` answers the empty list.
    ("importHandles", Rule::Charged(HOST_CALL)),
    ("kvOpenAt", Rule::Charged(HOST_CALL)),
    ("kvClose", Rule::Charged(HOST_CALL)),
    ("kvPut", Rule::Charged(DATABASE_CALL)),
    ("kvRemove", Rule::Charged(DATABASE_CALL)),
    ("kvGet", Rule::Charged(DATABASE_CALL)),
    ("kvScan", Rule::Charged(DATABASE_CALL)),
    ("kvRemoveRange", Rule::Charged(DATABASE_CALL)),
    // The root, for a service that cannot fail (nothing is counted there)
    ("indexSetRoot", Rule::Charged(HOST_CALL)),
    // A hash: [`SHA256_BYTE`] for each byte of its input, not
    // [`HOST_BYTE`], and nothing for the 32 bytes it writes
    ("sha256", Rule::Charged(HOST_CALL)),
    // Everything else: other services, the clock, chance, this node's own
    // limits and stores, the network, and the events a transaction makes
    // (no database by its number, whatever the service's flags). `call`
    // is refused whatever it names: an index service is alone with its
    // database (gofractally/psibase#3406).
    ("call", Rule::Refused),
    ("kvOpen", Rule::Refused),
    ("exportHandles", Rule::Refused),
    ("kvGetStorageUsage", Rule::Refused),
    ("merkleSet", Rule::Refused),
    ("merkleEvent", Rule::Refused),
    ("merkleCount", Rule::Refused),
    ("getCalledServices", Rule::Refused),
    ("clockTimeGet", Rule::Refused),
    ("getRandom", Rule::Refused),
    ("setMaxCpuTime", Rule::Refused),
    ("checkoutSubjective", Rule::Refused),
    ("commitSubjective", Rule::Refused),
    ("abortSubjective", Rule::Refused),
    ("socketOpen", Rule::Refused),
    ("socketSend", Rule::Refused),
    ("socketSetFlags", Rule::Refused),
    ("socketSubscribe", Rule::Refused),
    ("readFile", Rule::Refused),
    ("fileAppend", Rule::Refused),
    ("fileCommit", Rule::Refused),
    ("fileRemove", Rule::Refused),
    ("fileSize", Rule::Refused),
    ("fileRead", Rule::Refused),
    ("emitEvent", Rule::Refused),
    ("indexEvent", Rule::Refused),
    ("indexGasStated", Rule::Refused),
    // A number of the thread's own for the block: nothing is read
    ("getSequence", Rule::Charged(HOST_CALL)),
    ("eventsRegion", Rule::Refused),
    ("eventsWait", Rule::Refused),
    ("vault", Rule::Refused),
];

pub fn rule(name: &str) -> Rule {
    RULES
        .iter()
        .find(|(known, _)| *known == name)
        .map_or(Rule::Refused, |(_, rule)| *rule)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every host function the engine links has a rule, and there is no
    /// rule for a function that does not exist.
    #[test]
    fn every_host_function_has_a_rule() {
        let names: Vec<&str> = psizam::admission::HOST_FUNCTIONS
            .iter()
            .chain(psizam::admission::LOCAL_HOST_FUNCTIONS)
            .map(|function| function.name)
            .collect();
        for name in &names {
            assert!(
                RULES.iter().any(|(known, _)| known == name),
                "{name} has no rule"
            );
        }
        for (known, _) in RULES {
            assert!(names.contains(known), "{known} is not a host function");
            assert_eq!(
                RULES.iter().filter(|(other, _)| other == known).count(),
                1,
                "{known}"
            );
        }
    }
}
