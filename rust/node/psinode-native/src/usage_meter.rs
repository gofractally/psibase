//! The part of `UsageMeter.{hpp,cpp}` and of `NativeFunctions.cpp`'s
//! `applySocketIdentity` that a service can observe without a usage meter:
//! the checks native code makes on the two rows of `nativeSession` that are
//! messages to it and are never stored.
//!
//! The usage meter itself (who is charged for what) is not ported (plan
//! T28). The C++ makes these checks with metering on or off, and a service
//! whose write is refused aborts, so the checks are here in full and in the
//! C++ order; what the C++ does after them with its meter is marked where it
//! would go.

use crate::db::Database;
use crate::error::{check, Error, Result};
use psibase::{AccountNumber, DbId, RunOriginRow, SocketIdentityRow};
use psio::pssz::Pssz;

fn strict<T>(bytes: &[u8]) -> bool
where
    T: psio::pssz::PsszPack<Pssz> + psio::pssz::PsszValidate<Pssz>,
{
    psio::pssz::validate_strict::<Pssz, T>(bytes).is_ok()
}

/// C++ `checkSocketIdentityWriter` (gofractally/psibase#2372). A
/// `SocketIdentityRow` says whose a socket's requests are, and so whom the
/// node charges for them. It is taken from the local service `x-http`
/// only: `x-http` is the code that verified the request's login token. Any
/// local service that is privileged can hold a handle to `nativeSession`; a
/// chain service that has the name is not the node's `x-http`.
pub fn check_socket_identity_writer(writer: AccountNumber, writer_is_local: bool) -> Result<()> {
    check(
        writer_is_local && writer == psibase::PROXY_SERVICE,
        "Only x-http may say whose a socket's requests are",
    )
}

/// C++ `applySocketIdentity`, as far as it goes with no meter or with
/// metering off: the row is well formed and under its own key.
pub fn apply_socket_identity(key: &[u8], value: &[u8]) -> Result<()> {
    check(
        strict::<SocketIdentityRow>(value),
        "SocketIdentityRow has invalid format",
    )?;
    let row: SocketIdentityRow = psio::from_pssz_trusted(value);
    check(
        key == psio::to_key(&row.key()).as_slice(),
        "SocketIdentityRow has incorrect key",
    )?;
    // No usage meter (plan T28). With metering on the C++ goes on to refuse
    // a row that names nobody or names what is not an account or a visitor,
    // and to make the socket's requests that identity's.
    Ok(())
}

/// Whether `account` is an account as the usage meter means it (C++
/// `isValid(UsageIdentity::account(a))` and the comparison beside it in
/// `applyRunOrigin`): a number that is the number of a name, and that name.
fn is_account(account: AccountNumber) -> bool {
    let name = account.to_string();
    if name.is_empty() || name.len() > 64 {
        return false;
    }
    let Ok(named) = name.parse::<AccountNumber>() else {
        return false;
    };
    named.value != 0 && named.to_string() == name && named == account
}

/// C++ `applyRunOrigin` (gofractally/psibase#2368): what native does with a
/// write of a `RunOriginRow` to `nativeSession`, which `x-run::postFor`
/// makes right after it writes the run's row. The write is a message and is
/// never stored. `writer` is the service whose code is making the write and
/// `writer_is_local` whether that code is the node's own.
///
/// Fails, and changes nothing, unless all of these hold, checked in this
/// order:
/// - the writer is the local service `x-run`;
/// - the row is well formed, under its own key, and names an account that
///   is a valid account name;
/// - the `RunRow` of that run exists in `db` as the writer sees it now
///   (inside the section that posted it, if it is in one).
///
/// There is nothing to remove later: the row does not exist after the
/// write, and the origin the C++ meter keeps for the run goes when the
/// run's row is removed (`noteRunRemoved`), which is the meter's.
pub fn apply_run_origin(
    db: &Database,
    writer: AccountNumber,
    writer_is_local: bool,
    key: &[u8],
    value: &[u8],
) -> Result<()> {
    check(
        writer_is_local && writer == psibase::RUN_SERVICE,
        "Only x-run may say which account a run is posted for",
    )?;
    check(
        strict::<RunOriginRow>(value),
        "RunOriginRow has invalid format",
    )?;
    let row: RunOriginRow = psio::from_pssz_trusted(value);
    check(
        key == psio::to_key(&row.key()).as_slice(),
        "RunOriginRow has incorrect key",
    )?;
    check(
        is_account(row.account),
        "RunOriginRow does not name an account",
    )?;
    if db
        .kv_get_raw(DbId::NativeSubjective, &psio::to_key(&psibase::run_key(row.run)))?
        .is_none()
    {
        return Err(Error::msg("RunOriginRow names a run that does not exist"));
    }
    // NOT PORTED, gofractally/psibase#2368: the charge. Here the C++ sets
    // the usage origin of the run to the account's record
    // (`meter->setRunOrigin(row.run, meter->find(identity))`), so that the
    // run, its continuation and the runs they post are charged to the
    // account and not to the node. The Rust node has no usage meter (plan
    // T28) and charges nobody, which is what the C++ does with metering off.
    // No service can see the difference: the origin is read by the meter
    // only (`BlockContext::callRun`).
    Ok(())
}
