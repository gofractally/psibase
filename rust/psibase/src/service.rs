use crate::services::transact::ServiceMethod;
use crate::{native_raw, AccountNumber, Action, MethodNumber};
use psio::interface::Method;
use serde::de::DeserializeOwned;
use serde::Serialize;

#[cfg(target_family = "wasm")]
static mut SERVICE: AccountNumber = AccountNumber::new(0);

#[cfg(target_family = "wasm")]
static mut SENDER: AccountNumber = AccountNumber::new(0);

/// Get currently-executing service
///
/// If the currently-executing WASM is a service, then this
/// returns the service's account. If the currently-executing
/// code is not WASM, or is not a service, then this returns 0.
#[cfg(target_family = "wasm")]
pub fn get_service() -> AccountNumber {
    unsafe { SERVICE }
}

/// Get currently-executing service
///
/// If the currently-executing WASM is a service, then this
/// returns the service's account. If the currently-executing
/// code is not WASM, or is not a service, then this returns 0.
#[cfg(not(target_family = "wasm"))]
pub fn get_service() -> AccountNumber {
    AccountNumber::new(0)
}

/// Get sender of currently-executing action
///
/// If the currently-executing WASM is a service, then this
/// returns the current action's sender. If the
/// currently-executing code is not WASM, or is not a service,
/// then this returns 0.
#[cfg(target_family = "wasm")]
pub fn get_sender() -> AccountNumber {
    unsafe { SENDER }
}

/// Get sender of currently-executing action
///
/// If the currently-executing WASM is a service, then this
/// returns the current action's sender. If the
/// currently-executing code is not WASM, or is not a service,
/// then this returns 0.
#[cfg(not(target_family = "wasm"))]
pub fn get_sender() -> AccountNumber {
    AccountNumber::new(0)
}

// The service's `start` entry point sets this. Nothing else
// should call it.
#[doc(hidden)]
#[cfg(target_family = "wasm")]
pub unsafe fn set_service(_acc: AccountNumber) {
    SERVICE = _acc;
}

// The service's `called` entry point sets this. Nothing else
// should call it. The entry point must restore the previous
// version when it returns.
#[doc(hidden)]
#[cfg(target_family = "wasm")]
pub unsafe fn set_sender(_acc: AccountNumber) {
    SENDER = _acc;
}

#[doc(hidden)]
#[cfg(target_family = "wasm")]
pub fn service_start() {
    std::panic::set_hook(Box::new(|info| {
        let payload = info.payload();
        let msg: &str = if let Some(s) = payload.downcast_ref::<&str>() {
            *s
        } else if let Some(s) = payload.downcast_ref::<String>() {
            &*s
        } else {
            ""
        };
        crate::abort_message(msg)
    }))
}

pub trait ProcessActionStruct {
    type Output;

    /// `ArgStruct` is the argument record of the action
    /// (`psio_actions::args::<action>`).
    fn process<
        Return: psio::json::JsonText,
        ArgStruct: Method + psio::json::JsonText + Serialize + DeserializeOwned,
    >(
        self,
    ) -> Self::Output;
}

pub trait WithActionStruct {
    fn with_action_struct<P: ProcessActionStruct>(action: &str, process: P) -> Option<P::Output>;
}

/// Who carries a call of an action. `args` is the action's argument
/// record (`psio_actions::args::<action>`); its PSSZ is the action's
/// `rawData`.
pub trait Caller: Clone {
    type ReturnsNothing;
    type ReturnType<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>;

    fn call_returns_nothing<Args: Method>(
        &self,
        method: MethodNumber,
        args: Args,
    ) -> Self::ReturnsNothing;

    /// `Ret` is the result of the method `Args`. A caller that reads the
    /// bytes that come back reads them as the method declares its result
    /// (`Args::result_from_pssz`: validated, `returns(...)` applied).
    fn call<
        Ret: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>,
        Args: Method<Result = Ret>,
    >(
        &self,
        method: MethodNumber,
        args: Args,
    ) -> Self::ReturnType<Ret>;
}

#[derive(Clone, Default)]
pub struct JustSchema;

impl Caller for JustSchema {
    type ReturnsNothing = ();
    type ReturnType<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>> = ();

    fn call_returns_nothing<Args: Method>(&self, _method: MethodNumber, _args: Args) {}
    fn call<
        Ret: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>,
        Args: Method<Result = Ret>,
    >(
        &self,
        _method: MethodNumber,
        _args: Args,
    ) {
    }
}

#[derive(Clone, Default)]
pub struct ServiceCaller {
    pub sender: AccountNumber,
    pub service: AccountNumber,
    pub flags: u64,
}

/// An [`Action`] that holds its arguments instead of their bytes: it has
/// the wire of `Action`, and the arguments are written straight into the
/// buffer of the action (`psio::pssz::PackedRef`).
#[derive(psio::PsszPack)]
#[allow(non_snake_case)]
struct ActionRef<'a, A: psio::pssz::PsszPack<psio::Pssz>> {
    sender: AccountNumber,
    service: AccountNumber,
    method: MethodNumber,
    rawData: psio::pssz::PackedRef<'a, A>,
}

/// The packed [`Action`] of a call, in one buffer: the same bytes as
/// packing the arguments and then an `Action` around them.
fn pack_action<A: psio::pssz::PsszPack<psio::Pssz>>(
    sender: AccountNumber,
    service: AccountNumber,
    method: MethodNumber,
    args: &A,
) -> Vec<u8> {
    psio::to_pssz(&ActionRef {
        sender,
        service,
        method,
        rawData: psio::pssz::PackedRef::new(args),
    })
}

impl ServiceCaller {
    fn action<Args: Method>(&self, method: MethodNumber, args: &Args) -> Vec<u8> {
        pack_action(self.sender, self.service, method, args)
    }
}

impl Caller for ServiceCaller {
    type ReturnsNothing = ();
    type ReturnType<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>> = T;

    fn call_returns_nothing<Args: Method>(&self, method: MethodNumber, args: Args) {
        crate::call_or_abort(
            self.sender,
            self.service,
            method,
            &psio::to_pssz(&args),
            self.flags,
        );
    }

    fn call<
        Ret: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>,
        Args: Method<Result = Ret>,
    >(
        &self,
        method: MethodNumber,
        args: Args,
    ) -> Ret {
        let ret = crate::call_or_abort(
            self.sender,
            self.service,
            method,
            &psio::to_pssz(&args),
            self.flags,
        );
        // The result of another service: validated as the method declares it.
        Args::result_from_pssz(&ret).unwrap_or_else(|e| {
            crate::abort_message(&format!(
                "value returned from {} was not serialized as expected: {e}",
                Args::NAME
            ))
        })
    }
}

#[derive(Clone, Default)]
pub struct ActionPacker {
    pub sender: AccountNumber,
    pub service: AccountNumber,
}

impl Caller for ActionPacker {
    type ReturnsNothing = Action;
    type ReturnType<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>> =
        Action;

    fn call_returns_nothing<Args: Method>(&self, method: MethodNumber, args: Args) -> Action {
        Action {
            sender: self.sender,
            service: self.service,
            method,
            rawData: psio::to_pssz(&args).into(),
        }
    }

    fn call<
        Ret: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>,
        Args: Method<Result = Ret>,
    >(
        &self,
        method: MethodNumber,
        args: Args,
    ) -> Action {
        self.call_returns_nothing(method, args)
    }
}

pub trait ServiceWrapper {
    const SERVICE: AccountNumber;
    type Actions<T: Caller>;
    fn with_caller<T: Caller>(caller: T) -> Self::Actions<T>;

    /// Call another service.
    ///
    /// This method returns an object which has methods
    /// (one per action) which call another service and return the result from the call.
    /// This method is only usable by services.
    ///
    /// This method defaults `sender` to [`psibase::get_sender`] and `service` to `Self::SERVICE`.
    fn call() -> Self::Actions<ServiceCaller> {
        Self::call_from_to(get_service(), Self::SERVICE)
    }

    /// Call another service.
    ///
    /// This method returns an object which has methods
    /// (one per action) which call another service and return the result from the call.
    /// This method is only usable by services.
    ///
    /// This method defaults `sender` to [`psibase::get_sender`].
    fn call_to(service: AccountNumber) -> Self::Actions<ServiceCaller> {
        Self::call_from_to(get_service(), service)
    }

    /// Call another service.
    ///
    /// This method returns an object which has methods
    /// (one per action) which call another service and return the result from the call.
    /// This method is only usable by services.
    ///
    /// This method defaults `service` to `Self::SERVICE`.
    fn call_from(sender: AccountNumber) -> Self::Actions<ServiceCaller> {
        Self::call_from_to(sender, Self::SERVICE)
    }

    /// Call another service.
    ///
    /// This method returns an object which has methods
    /// (one per action) which call another service and return the result from the call.
    /// This method is only usable by services.
    fn call_from_to(sender: AccountNumber, service: AccountNumber) -> Self::Actions<ServiceCaller> {
        Self::with_caller(ServiceCaller {
            sender,
            service,
            flags: 0,
        })
    }

    /// Call another service using [runAs](psibase::services::transact::Actions::runAs).
    ///
    /// This method returns an object which has methods
    /// (one per action) which call another service via `runAs` and return the result from the call.
    /// The action will run with `sender` set to the provided account and `service` to `Self::SERVICE`.
    ///
    /// This will fail unless certain conditions are met. See [runAs](psibase::services::transact::Actions::runAs)
    /// documentation for more details.
    fn call_as(sender: AccountNumber) -> Self::Actions<RunAsCaller> {
        Self::call_as_extend(sender, Vec::new())
    }

    /// Call another service using [runAs](psibase::services::transact::Actions::runAs).
    ///
    /// This method returns an object which has methods
    /// (one per action) which call another service via `runAs` and return the result from the call.
    /// The action will run with `sender` set to the provided account and `service` to `Self::SERVICE`.
    ///
    /// This will fail unless certain conditions are met. See [runAs](psibase::services::transact::Actions::runAs)
    /// documentation for more details.
    ///
    /// This method also accepts `allowedActions` for nested `runAs` calls.
    fn call_as_extend(
        sender: AccountNumber,
        allowed_actions: Vec<ServiceMethod>,
    ) -> Self::Actions<RunAsCaller> {
        Self::with_caller(RunAsCaller {
            sender,
            service: Self::SERVICE,
            allowed_actions,
        })
    }

    /// Call another service in RPC mode.
    ///
    /// This method returns an object which has methods
    /// (one per action) which call another service and return the result from the call.
    /// This method is only usable by services.
    ///
    /// This method defaults `sender` to [`psibase::get_sender`] and `service` to `Self::SERVICE`.
    fn rpc() -> Self::Actions<ServiceCaller> {
        Self::with_caller(ServiceCaller {
            sender: get_service(),
            service: Self::SERVICE,
            flags: 1,
        })
    }

    /// Pack actions into [psibase::Action](psibase::Action).
    ///
    /// This method returns an object which has methods
    /// (one per action) which pack the action's arguments as PSSZ and
    /// return a [psibase::Action](psibase::Action). The `pack_*` series of
    /// functions is mainly useful to applications which push transactions
    /// to blockchains.
    ///
    /// This method defaults both `sender` and `service` to `Self::SERVICE`.
    fn pack() -> Self::Actions<ActionPacker> {
        Self::pack_from_to(Self::SERVICE, Self::SERVICE)
    }

    /// Pack actions into [psibase::Action](psibase::Action).
    ///
    /// This method returns an object which has methods
    /// (one per action) which pack the action's arguments as PSSZ and
    /// return a [psibase::Action](psibase::Action). The `pack_*` series of
    /// functions is mainly useful to applications which push transactions
    /// to blockchains.
    ///
    /// This method defaults `sender` to `Self::SERVICE`.
    fn pack_to(service: AccountNumber) -> Self::Actions<ActionPacker> {
        Self::pack_from_to(Self::SERVICE, service)
    }

    /// Pack actions into [psibase::Action](psibase::Action).
    ///
    /// This method returns an object which has methods
    /// (one per action) which pack the action's arguments as PSSZ and
    /// return a [psibase::Action](psibase::Action). The `pack_*` series of
    /// functions is mainly useful to applications which push transactions
    /// to blockchains.
    ///
    /// This method defaults `service` to `Self::SERVICE`.
    fn pack_from(sender: AccountNumber) -> Self::Actions<ActionPacker> {
        Self::pack_from_to(sender, Self::SERVICE)
    }

    /// Pack actions into [psibase::Action](psibase::Action).
    ///
    /// This method returns an object which has methods
    /// (one per action) which pack the action's arguments as PSSZ and
    /// return a [psibase::Action](psibase::Action). The `pack_*` series of
    /// functions is mainly useful to applications which push transactions
    /// to blockchains.
    fn pack_from_to(sender: AccountNumber, service: AccountNumber) -> Self::Actions<ActionPacker> {
        Self::with_caller(ActionPacker { sender, service })
    }
}

#[derive(Clone, Default)]
pub struct RunAsCaller {
    pub sender: AccountNumber,
    pub service: AccountNumber,
    pub allowed_actions: Vec<ServiceMethod>,
}

impl Caller for RunAsCaller {
    type ReturnsNothing = ();
    type ReturnType<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>> = T;

    fn call_returns_nothing<Args: Method>(&self, method: MethodNumber, args: Args) {
        let action = Action {
            sender: self.sender,
            service: self.service,
            method,
            rawData: psio::to_pssz(&args).into(),
        };
        crate::services::transact::Wrapper::call().runAs(action, self.allowed_actions.clone());
    }

    fn call<
        Ret: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>,
        Args: Method<Result = Ret>,
    >(
        &self,
        method: MethodNumber,
        args: Args,
    ) -> Ret {
        let action = Action {
            sender: self.sender,
            service: self.service,
            method,
            rawData: psio::to_pssz(&args).into(),
        };
        let ret =
            crate::services::transact::Wrapper::call().runAs(action, self.allowed_actions.clone());
        Args::result_from_pssz(&ret).unwrap_or_else(|e| {
            crate::abort_message(&format!(
                "value returned from {} was not serialized as expected: {e}",
                Args::NAME
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(psio::PsszPack)]
    struct Transfer {
        to: AccountNumber,
        amount: u64,
        memo: String,
    }

    // A call is packed in one buffer; the bytes are those of the two-step
    // form (the arguments, then the action around them).
    #[test]
    fn a_call_packed_in_place_has_the_bytes_of_the_action() {
        let sender = AccountNumber::from_exact("alice").unwrap();
        let service = AccountNumber::from_exact("tokens").unwrap();
        let method = MethodNumber::from("credit");
        for args in [
            Transfer {
                to: AccountNumber::from_exact("bob").unwrap(),
                amount: 5,
                memo: "rent".into(),
            },
            Transfer {
                to: AccountNumber::from_exact("carol").unwrap(),
                amount: u64::MAX,
                memo: "x".repeat(70_000),
            },
        ] {
            let two_step = psio::to_pssz(&Action {
                sender,
                service,
                method,
                rawData: psio::to_pssz(&args).into(),
            });
            assert!(pack_action(sender, service, method, &args) == two_step);
        }
        let none = psio::to_pssz(&Action {
            sender,
            service,
            method,
            rawData: psio::to_pssz(&()).into(),
        });
        assert!(pack_action(sender, service, method, &()) == none);
    }
}
