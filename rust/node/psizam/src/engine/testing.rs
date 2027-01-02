//! A test double for the host functions, and the scenario runner the
//! differential test drives.
//!
//! Both have a C++ twin in `cpp-reference/vm_reference.cpp`, which runs the
//! same scenario on the C++ node's engine stack (psizam's wasmtime backend
//! header over the shim, with costs from the node's own admission) and
//! prints the same lines. The semantics of the double are defined here and
//! there, identically, and nowhere else: they are not the node's native
//! functions, only enough behaviour to exercise the boundary (pointers into
//! memory, results, host errors, calls that re-enter).
//!
//! The double:
//!
//! | function | what the double does |
//! |---|---|
//! | `writeConsole(s)` | appends `s` to the console |
//! | `abortMessage(s)` | fails with the message `s` |
//! | `setRetval(d)` | the return value becomes `d` |
//! | `getResult(dest, destSize, off)` | delivers the result from `off`; returns the result's size |
//! | `clockTimeGet(id, p)` | writes `0x0123456789abcdef + id` to `*p`; returns 0 |
//! | `getRandom(dest)` | fills `dest` with `7 * i + 1` |
//! | `setMaxCpuTime(ns)` | remembers `ns` |
//! | `kvPut`, `kvGet`, `kvRemove` | one ordered map, whatever the handle; `kvPut` returns the old size or -1 and obeys its flags; `kvGet` delivers the value and returns its size, or -1 |
//! | `call(target, a, b, args, flags, dest, destSize)` | see below |
//! | anything else | fails with "`name`: not implemented by the test double" |
//!
//! An answer goes to the caller by the destination rule of the host API
//! (`deliver`): into `(dest, destSize)`, or with `destSize <= 0` through the
//! calling instance's `psibase_alloc`, charged 4,096 bytes of stack; while
//! that export runs every host call but `abortMessage` fails.
//!
//! `call`: the node's rule for the stack (`NativeFunctions::call`): with less
//! than 4,096 bytes remaining it fails with "stack overflow"; the callee
//! starts with the remainder minus 4,096. The first number says whom to
//! call, the next two are the first two arguments of `called` (the others
//! are zero; `args` is only checked to be in memory). Target 0 is the
//! calling instance itself, re-entered while its call is suspended in the
//! host function. Target 1 is a second instance of the same module in a
//! store of its own, created and initialized (`start(2)`) at the first such
//! call; it has no peer of its own. Afterwards the callee's return value is
//! the caller's result, delivered to the caller, and its size is returned.

use crate::engine::{
    classify, host_imports, CallError, EngineOptions, EntryPoint, FloatProfile, Host, HostContext,
    HostError, HostResult, Instance, InstanceLimits, Module, Ptr, Runtime, Scope, Span, Value,
    VmOptions, STACK_USAGE_FOR_CALL,
};
use std::collections::BTreeMap;
use std::rc::Rc;

/// Makes the peer instance of a double.
pub type PeerFactory = Rc<dyn Fn() -> Result<Instance<Double>, CallError>>;

/// The state of the test double: what one store holds.
#[derive(Default)]
pub struct Double {
    pub console: Vec<u8>,
    pub retval: Vec<u8>,
    pub result: Vec<u8>,
    pub key: Vec<u8>,
    pub action: Vec<u8>,
    pub kv: BTreeMap<Vec<u8>, Vec<u8>>,
    pub max_cpu_time: u64,
    /// How many times `call` got as far as calling.
    pub calls: u32,
    /// The instance's `psibase_alloc` is running for a host call's answer:
    /// any host call it makes but `abortMessage` fails, as on the node.
    pub in_alloc: bool,
    pub peer: Option<Box<Instance<Double>>>,
    pub peer_factory: Option<PeerFactory>,
}

fn unimplemented<R>(name: &str) -> HostResult<R> {
    Err(HostError::msg(format!(
        "{name}: not implemented by the test double"
    )))
}

/// The destination rule (`doc/consensus/host-api.md`, section 1) as the
/// double applies it: `bytes` into the caller's `dest_size` bytes at
/// `dest` and `full` returned; or, `dest_size <= 0`, through the calling
/// instance's `psibase_alloc` and `(full << 32) | ptr` returned.
fn deliver(
    cx: &mut HostContext<'_, Double>,
    bytes: &[u8],
    full: usize,
    dest: u32,
    dest_size: i32,
) -> HostResult<i64> {
    if dest_size > 0 {
        let count = bytes.len().min(dest_size as usize);
        // The whole destination must be the instance's, written or not
        cx.memory().slice(Span {
            ptr: dest,
            len: dest_size as u32,
        })?;
        cx.memory().copy_to(
            Span {
                ptr: dest,
                len: count as u32,
            },
            &bytes[..count],
        )?;
        return Ok(full as i64);
    }
    if dest != 0 {
        return Err(HostError::msg("the alloc form takes no destination"));
    }
    let cap = if dest_size == 0 {
        usize::MAX
    } else {
        dest_size.unsigned_abs() as usize
    };
    let count = bytes.len().min(cap);
    if count == 0 {
        return Ok((full as i64) << 32);
    }
    cx.host_mut().in_alloc = true;
    let made = cx.alloc(count as u32);
    cx.host_mut().in_alloc = false;
    let ptr = match made {
        Ok(Some(ptr)) => ptr,
        Ok(None) => return Err(HostError::msg("stack overflow")),
        Err(error) => return Err(HostError::msg(format!("psibase_alloc: {error}"))),
    };
    cx.memory().copy_to(
        Span {
            ptr,
            len: count as u32,
        },
        &bytes[..count],
    )?;
    Ok(((full as i64) << 32) | i64::from(ptr))
}

macro_rules! unimplemented_host_functions {
    ($( $rust:ident = $name:literal ( $($arg:ident : $ty:ty),* ) -> $ret:ty; )*) => {
        $( fn $rust(_: &mut HostContext<'_, Self>, $($arg: $ty),*) -> HostResult<$ret> {
            $( let _ = $arg; )*
            unimplemented($name)
        } )*
    };
}

impl Host for Double {
    fn enter(cx: &mut HostContext<'_, Self>, name: &'static str) -> HostResult<()> {
        if cx.host().in_alloc && name != "abortMessage" {
            return Err(HostError::msg(format!(
                "{name} was called while psibase_alloc runs"
            )));
        }
        Ok(())
    }

    fn get_result(
        cx: &mut HostContext<'_, Self>,
        dest: u32,
        dest_size: i32,
        offset: u32,
    ) -> HostResult<i64> {
        let result = cx.host().result.clone();
        let from = (offset as usize).min(result.len());
        deliver(cx, &result[from..], result.len(), dest, dest_size)
    }

    fn write_console(cx: &mut HostContext<'_, Self>, text: Span) -> HostResult<()> {
        let (memory, host) = cx.memory_and_host();
        host.console.extend_from_slice(memory.slice(text)?);
        Ok(())
    }

    fn abort_message(cx: &mut HostContext<'_, Self>, text: Span) -> HostResult<()> {
        let memory = cx.memory();
        let message = String::from_utf8_lossy(memory.slice(text)?).into_owned();
        Err(HostError::msg(message))
    }

    fn clock_time_get(cx: &mut HostContext<'_, Self>, id: u32, time: Ptr<u64>) -> HostResult<i32> {
        cx.memory()
            .write_u64(time, 0x0123_4567_89ab_cdef + u64::from(id))?;
        Ok(0)
    }

    fn get_random(cx: &mut HostContext<'_, Self>, dest: Span) -> HostResult<()> {
        let mut memory = cx.memory();
        for (i, byte) in memory.slice_mut(dest)?.iter_mut().enumerate() {
            *byte = (7 * i + 1) as u8;
        }
        Ok(())
    }

    fn set_max_cpu_time(cx: &mut HostContext<'_, Self>, nanoseconds: u64) -> HostResult<()> {
        cx.host_mut().max_cpu_time = nanoseconds;
        Ok(())
    }

    /// The double's `call`: `sender` chooses the target (0 this instance,
    /// 1 the peer), which is entered with `service` and `method` as its
    /// first two words. The arguments are not placed.
    fn call(
        cx: &mut HostContext<'_, Self>,
        sender: u64,
        service: u64,
        method: u64,
        args: Span,
        flags: u64,
        dest: u32,
        dest_size: i32,
    ) -> HostResult<i64> {
        let remaining = cx.stack_remaining();
        if remaining < STACK_USAGE_FOR_CALL {
            return Err(HostError::msg("stack overflow"));
        }
        let stack = remaining - STACK_USAGE_FOR_CALL;
        cx.memory().slice(args)?;
        if flags != 0 {
            return Err(HostError::msg(format!("Invalid call flags: {flags}")));
        }
        let (a, b) = (service, method);
        cx.host_mut().calls += 1;
        match sender {
            0 => {
                cx.run(stack, |cx| cx.enter(EntryPoint::Called, &[a, b, 0, 0, 0]))?;
                let host = cx.host_mut();
                host.result = host.retval.clone();
            }
            1 => {
                let host = cx.host_mut();
                let outcome;
                let peer = match host.peer.take() {
                    Some(mut peer) => {
                        outcome = peer.run(stack, |peer| {
                            peer.enter(EntryPoint::Called, &[a, b, 0, 0, 0])
                        });
                        peer
                    }
                    None => {
                        let Some(factory) = host.peer_factory.clone() else {
                            return Err(HostError::msg("call: no peer"));
                        };
                        let mut peer = Box::new(factory()?);
                        // A peer that does not initialize is not kept.
                        peer.init(stack, 2)?;
                        outcome = peer.enter(EntryPoint::Called, &[a, b, 0, 0, 0]);
                        peer
                    }
                };
                let retval = peer.host().retval.clone();
                let host = cx.host_mut();
                host.peer = Some(peer);
                outcome?;
                host.result = retval;
            }
            _ => return Err(HostError::msg("call: unknown target")),
        }
        let result = cx.host().result.clone();
        deliver(cx, &result, result.len(), dest, dest_size)
    }

    fn set_retval(cx: &mut HostContext<'_, Self>, data: Span) -> HostResult<()> {
        let (memory, host) = cx.memory_and_host();
        host.retval = memory.slice(data)?.to_vec();
        Ok(())
    }

    fn kv_put(
        cx: &mut HostContext<'_, Self>,
        _handle: u32,
        key: Span,
        value: Span,
        flags: u32,
    ) -> HostResult<i64> {
        let (memory, host) = cx.memory_and_host();
        let key = memory.slice(key)?.to_vec();
        let was = host.kv.get(&key).map_or(-1, |value| value.len() as i64);
        let write = match flags {
            0 => true,
            1 => was < 0,
            2 => was >= 0,
            _ => return Err(HostError::msg("kvPut: unknown flags")),
        };
        if write {
            host.kv.insert(key, memory.slice(value)?.to_vec());
        }
        Ok(was)
    }

    fn kv_remove(cx: &mut HostContext<'_, Self>, _handle: u32, key: Span) -> HostResult<()> {
        let (memory, host) = cx.memory_and_host();
        host.kv.remove(memory.slice(key)?);
        Ok(())
    }

    fn kv_get(
        cx: &mut HostContext<'_, Self>,
        _handle: u32,
        key: Span,
        dest: u32,
        dest_size: i32,
        offset: u32,
    ) -> HostResult<i64> {
        let (memory, host) = cx.memory_and_host();
        let Some(value) = host.kv.get(memory.slice(key)?).cloned() else {
            return Ok(-1);
        };
        let from = (offset as usize).min(value.len());
        deliver(cx, &value[from..], value.len(), dest, dest_size)
    }

    unimplemented_host_functions! {
        kv_open = "kvOpen" (db: u32, prefix: Span, mode: u32) -> u32;
        kv_open_at = "kvOpenAt" (handle: u32, prefix: Span, mode: u32) -> u32;
        kv_close = "kvClose" (handle: u32) -> ();
        export_handles = "exportHandles" (data: Span) -> ();
        import_handles = "importHandles" (dest: u32, dest_size: i32) -> i64;
        kv_remove_range = "kvRemoveRange" (handle: u32, lower: Span, upper: Span, flags: u32, max_rows: u32) -> i64;
        kv_scan = "kvScan" (handle: u32, lower: Span, upper: Span, flags: u32, dest: u32, dest_size: i32, max_rows: u32, max_value: u32) -> i64;
        kv_get_storage_usage = "kvGetStorageUsage" (dest: u32, dest_size: i32) -> i64;
        merkle_set = "merkleSet" (key: Span, value: u32, value_len: u32) -> ();
        merkle_event = "merkleEvent" (emitter: u64, key: Span, value: Span) -> u32;
        merkle_count = "merkleCount" () -> u32;
        merkle_prove = "merkleProve" (key: Span, value: u32, value_len: u32, dest: u32, dest_size: i32) -> i64;
        checkout_subjective = "checkoutSubjective" () -> ();
        commit_subjective = "commitSubjective" () -> bool;
        abort_subjective = "abortSubjective" () -> ();
        socket_open = "socketOpen" (args: Span) -> i32;
        socket_send = "socketSend" (fd: i32, message: Span, flags: u32) -> i32;
        socket_set_flags = "socketSetFlags" (fd: i32, mask: u32, value: u32) -> i32;
        read_file = "readFile" (path: Span, dest: u32, dest_size: i32) -> i64;
        emit_event = "emitEvent" (kind: u32, event: Span) -> ();
        file_append = "fileAppend" (name: Span, data: Span) -> i32;
        file_commit = "fileCommit" (pending: Span, name: Span) -> i32;
        file_remove = "fileRemove" (name: Span, pending: u32) -> i32;
        file_size = "fileSize" (name: Span, pending: u32) -> i64;
        file_read = "fileRead" (name: Span, offset: u64, dest: u32, dest_size: i32) -> i64;
        socket_subscribe = "socketSubscribe" (fd: i32, subscription: Span) -> i32;
        events_region = "eventsRegion" (region: Span) -> u32;
        events_wait = "eventsWait" (region: Span, consumed: u32) -> u32;
        vault = "vault" (request: Span) -> u32;
        index_event = "indexEvent" (gas: u64, thread: u32, service: u64, key: Span, value: Span, flags: u32) -> u32;
        index_gas_stated = "indexGasStated" () -> u64;
        get_sequence = "getSequence" () -> u64;
        get_called_services = "getCalledServices" (dest: u32, dest_size: i32) -> i64;
        sha256 = "sha256" (data: Span, out: Ptr<[u8; 32]>) -> ();
    }
}

/// FNV-1a 64 over bytes, as 16 hex digits.
pub fn fnv(bytes: impl IntoIterator<Item = u8>) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        h ^= u64::from(byte);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| {
            if matches!(c, '\n' | '\r' | '\t') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

fn parse_int(text: &str) -> Result<i128, String> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let value = match digits.strip_prefix("0x") {
        Some(hex) => i128::from_str_radix(hex, 16),
        None => digits.parse::<i128>(),
    }
    .map_err(|_| format!("not a number: {text}"))?;
    Ok(if negative { -value } else { value })
}

fn parse_value(text: &str) -> Result<Value, String> {
    let (ty, value) = text
        .split_once(':')
        .ok_or_else(|| format!("argument without a type: {text}"))?;
    let bits = |digits: usize| -> Result<u128, String> {
        if value.len() != digits {
            return Err(format!("{ty} takes {digits} hex digits: {text}"));
        }
        u128::from_str_radix(value, 16).map_err(|_| format!("not hex: {text}"))
    };
    Ok(match ty {
        "i32" => Value::I32(parse_int(value)? as i32),
        "i64" => Value::I64(parse_int(value)? as i64),
        "f32" => Value::F32(bits(8)? as u32),
        "f64" => Value::F64(bits(16)? as u64),
        // The sixteen bytes in memory order.
        "v128" => Value::V128(u128::from_be_bytes(bits(32)?.to_le_bytes())),
        _ => return Err(format!("unknown type: {text}")),
    })
}

fn show_value(value: &Value) -> String {
    match value {
        Value::I32(v) => format!("i32:{v}"),
        Value::I64(v) => format!("i64:{v}"),
        Value::F32(v) => format!("f32:{v:08x}"),
        Value::F64(v) => format!("f64:{v:016x}"),
        Value::V128(v) => format!("v128:{}", hex(&v.to_le_bytes())),
    }
}

fn failure(error: &CallError, timed_out: bool) -> String {
    let class = classify::<()>(&Err(clone_class(error)), timed_out);
    let what = format!("{}\t{}", error.class(), one_line(&error.to_string()));
    if timed_out {
        // What it failed with is printed as well: the test compares that too.
        return format!("{class}\t{what}");
    }
    what
}

// `classify` takes the result; an error is not `Clone`, and only its class
// matters here.
fn clone_class(error: &CallError) -> CallError {
    match error {
        CallError::Trap { kind, message } => CallError::Trap {
            kind: *kind,
            message: message.clone(),
        },
        CallError::Host(e) => CallError::Host(HostError::msg(e.to_string())),
        CallError::PoolFull(m) => CallError::PoolFull(m.clone()),
        CallError::Instantiation(m) => CallError::Instantiation(m.clone()),
        CallError::NoExport(m) => CallError::NoExport(m.clone()),
        CallError::Engine(m) => CallError::Engine(m.clone()),
    }
}

/// Runs one scenario and returns what it printed. The command line is that
/// of `cpp-reference/vm-reference`, and so are the lines:
///
/// ```text
/// [--profile strict|performance] [--version N] [--pool N] [--debug]
/// [--mode module|service|local] [--set member=value]... FILE.wasm [STEP]...
/// ```
///
/// `--version N` is the code version (`vmVersion`) the module is admitted
/// and compiled under: its float profile and, for version 2, tail calls
/// (`doc/consensus/tail-calls.md`). Without it the version is the
/// profile's: 0 for strict, 1 for performance.
///
/// Steps, in order, on one instance:
///
/// * `stack=N`: the budget of the calls that follow (default
///   `max_stack_bytes`).
/// * `action=HEX`: the double's current action.
/// * `interrupt=MS`: fire the interrupter `MS` milliseconds into the next
///   call.
/// * `enter:start:A`, `enter:called:A:B`, `enter:serve`,
///   `enter:processTransaction`: an entry point.
/// * `exec:NAME`: a `() -> ()` export by name.
/// * `call:NAME[:ARG,ARG...]`: any export; `ARG` is `i32:N`, `i64:N`,
///   `f32:HEX8`, `f64:HEX16` (bits) or `v128:HEX32` (bytes in memory order).
/// * `memory`: size and hash of the linear memory.
/// * `state`: the double's console and return value and its count of calls
///   (also printed at the end); `clear` empties the console.
/// * `remaining`: the stack budget the instance holds.
/// * `init-budget`: the smallest stack budget with which a new instance of
///   the module initializes, found by bisection over `0..=max_stack_bytes`.
///
/// Before the first call the instance is initialized as the node does it
/// (`ExecutionContextImpl::init`): the budget is set, the module's start
/// function runs, then `start(1)` if the module exports it (a module
/// admitted as a service always does).
pub fn run_scenario(args: &[String]) -> Result<String, String> {
    let mut out = String::new();
    let mut profile = FloatProfile::Strict;
    let mut version: Option<u8> = None;
    let mut pool = 0u32;
    let mut debug = false;
    let mut scope = Scope::Module;
    let mut options = VmOptions::default();
    let mut rest = args.iter();
    let mut file = None;
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--profile" | "--version" | "--pool" | "--mode" | "--set" => {}
            "--debug" => {
                debug = true;
                continue;
            }
            _ => {
                file = Some(arg.clone());
                break;
            }
        }
        let value = rest
            .next()
            .ok_or_else(|| format!("{arg} needs a value"))?
            .as_str();
        match arg.as_str() {
            "--profile" => {
                profile = match value {
                    "strict" => FloatProfile::Strict,
                    "performance" => FloatProfile::Performance,
                    _ => return Err(format!("unknown profile {value}")),
                }
            }
            "--version" => version = Some(value.parse().map_err(|_| "bad --version".to_string())?),
            "--pool" => pool = value.parse().map_err(|_| "bad --pool".to_string())?,
            "--mode" => {
                scope = match value {
                    "module" => Scope::Module,
                    // (the corpus's host module writes to the console:
                    // the rule of a debug chain)
                    "service" => Scope::DebugChain,
                    "local" => Scope::Local,
                    _ => return Err(format!("unknown mode {value}")),
                }
            }
            _ => {
                let (name, number) = value
                    .split_once('=')
                    .ok_or_else(|| "--set takes member=value".to_string())?;
                let member = VmOptions::MEMBERS
                    .iter()
                    .find(|m| m.name == name)
                    .ok_or_else(|| format!("unknown member {name}"))?;
                (member.set)(&mut options, parse_int(number)? as u32);
            }
        }
    }
    let file = file.ok_or_else(|| "no module".to_string())?;
    let steps: Vec<&String> = rest.collect();
    let wasm = std::fs::read(&file).map_err(|e| format!("{file}: {e}"))?;

    let vm_version = version.unwrap_or(match profile {
        FloatProfile::Strict => 0,
        FloatProfile::Performance => 1,
    });
    let admitted = match crate::admission::admit_with(&wasm, &options, vm_version, scope) {
        Ok(admitted) => admitted,
        Err(refusal) => {
            out += &format!("admit refuse {}\n", one_line(&refusal.reason));
            return Ok(out);
        }
    };
    out += &format!(
        "admit accept functions={} costs={}\n",
        admitted.costs.len(),
        fnv(admitted.costs.iter().flat_map(|c| c.to_le_bytes()))
    );

    let imports = host_imports::<Double>()?;
    // The engine of the code version, as `Runtimes` makes it.
    let profile = admitted.float_profile;
    let mut engine_options = if pool != 0 {
        EngineOptions::pooled(profile, debug, pool)
    } else {
        EngineOptions::unpooled(profile, debug)
    };
    if crate::admission::admits_tail_calls(vm_version) {
        engine_options = engine_options.with_tail_calls();
    }
    let runtime = Rc::new(Runtime::new(engine_options, &imports)?);
    let module = match runtime
        .engine()
        .compile_metered(&wasm, &admitted.costs, None)
    {
        Ok(module) => module,
        Err(e) => {
            out += &format!("compile error\t{}\n", one_line(&e.to_string()));
            return Ok(out);
        }
    };
    out += "compile ok\n";

    let limits = InstanceLimits::of(&options);
    let factory: PeerFactory = {
        let runtime = runtime.clone();
        let module: Module = module.clone();
        Rc::new(move || runtime.instantiate(&module, Double::default(), limits))
    };
    let host = Double {
        peer_factory: Some(factory),
        ..Double::default()
    };
    let mut instance = match runtime.instantiate(&module, host, limits) {
        Ok(instance) => instance,
        Err(e) => {
            out += &format!("instantiate {}\n", failure(&e, false));
            return Ok(out);
        }
    };
    out += &format!(
        "entries start={} called={} serve={} processTransaction={}\n",
        u8::from(module.has_entry(EntryPoint::Start)),
        u8::from(module.has_entry(EntryPoint::Called)),
        u8::from(module.has_entry(EntryPoint::Serve)),
        u8::from(module.has_entry(EntryPoint::ProcessTransaction)),
    );
    out += "instantiate ok\n";

    let interrupter = instance.interrupter();
    let mut stack = options.max_stack_bytes;
    let mut interrupt_after = None;
    for step in steps {
        let (kind, argument) = match step.split_once(['=', ':']) {
            Some((kind, argument)) => (kind, argument),
            None => (step.as_str(), ""),
        };
        match kind {
            "stack" => {
                stack = parse_int(argument)? as u32;
                continue;
            }
            "action" => {
                let bytes: Result<Vec<u8>, _> = (0..argument.len() / 2)
                    .map(|i| u8::from_str_radix(&argument[2 * i..2 * i + 2], 16))
                    .collect();
                instance.host_mut().action = bytes.map_err(|_| "bad action".to_string())?;
                continue;
            }
            "interrupt" => {
                interrupt_after = Some(parse_int(argument)? as u64);
                continue;
            }
            "memory" => {
                let memory = instance.memory();
                out += &format!(
                    "memory bytes={} fnv={}\n",
                    memory.len(),
                    fnv(memory.iter().copied())
                );
                continue;
            }
            "state" => {
                let host = instance.host();
                out += &format!(
                    "state console={} retval={} calls={}\n",
                    hex(&host.console),
                    hex(&host.retval),
                    host.calls
                );
                continue;
            }
            "clear" => {
                instance.host_mut().console.clear();
                continue;
            }
            "remaining" => {
                out += &format!("remaining {}\n", instance.stack_remaining());
                continue;
            }
            "init-budget" => {
                // The smallest budget with which a new instance initializes
                // (its start function, then `start(1)`), by bisection; every
                // probe is an instance of its own.
                let probe = |stack: u32| -> Result<(), CallError> {
                    let mut fresh = runtime.instantiate(&module, Double::default(), limits)?;
                    if fresh.has_entry(EntryPoint::Start) {
                        fresh.init(stack, 1)
                    } else {
                        fresh.init_without_start(stack)
                    }
                };
                let overflowed = |outcome: &Result<(), CallError>| matches!(outcome, Err(e) if e.class() == "trap:stack_overflow");
                let top = probe(options.max_stack_bytes);
                if let Err(e) = &top {
                    out += &format!("init-budget fails {}\n", failure(e, false));
                    continue;
                }
                let (mut low, mut high) = (0u32, options.max_stack_bytes);
                let mut other = None;
                while low < high {
                    let middle = low + (high - low) / 2;
                    let outcome = probe(middle);
                    if outcome.is_ok() {
                        high = middle;
                    } else {
                        if !overflowed(&outcome) {
                            other = outcome.err();
                        }
                        low = middle + 1;
                    }
                }
                match other {
                    // Something other than the budget decided a probe.
                    Some(e) => out += &format!("init-budget {low} {}\n", failure(&e, false)),
                    None => out += &format!("init-budget {low}\n"),
                }
                continue;
            }
            "enter" | "exec" | "call" => {}
            _ => return Err(format!("unknown step {step}")),
        }

        // ExecutionContextImpl::run: the first call initializes.
        if !instance.initialized() {
            let outcome = if instance.has_entry(EntryPoint::Start) {
                instance.init(stack, 1)
            } else {
                instance.init_without_start(stack)
            };
            if let Err(e) = outcome {
                out += &format!("init {}\n", failure(&e, interrupter.fired()));
                break;
            }
        }

        let timer = interrupt_after.take().map(|ms| {
            let interrupter = interrupter.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(ms));
                interrupter.fire();
            })
        });
        let parts: Vec<&str> = argument.split(':').collect();
        let outcome: Result<Vec<Value>, CallError> = instance.run(stack, |instance| match kind {
            "enter" => {
                let number = |at: usize| -> u64 {
                    parts
                        .get(at)
                        .and_then(|text| parse_int(text).ok())
                        .unwrap_or(0) as u64
                };
                let entry = match parts[0] {
                    "start" => EntryPoint::Start,
                    "called" => EntryPoint::Called,
                    "serve" => EntryPoint::Serve,
                    _ => EntryPoint::ProcessTransaction,
                };
                // The script's two numbers first; an entry's other
                // parameters are zero
                let args: &[u64] = match entry {
                    EntryPoint::Start => &[number(1)],
                    EntryPoint::Called => &[number(1), number(2), 0, 0, 0],
                    _ => &[0, 0],
                };
                instance.enter(entry, args).map(|()| Vec::new())
            }
            "exec" => instance.call_void(parts[0]).map(|()| Vec::new()),
            _ => {
                // NAME, or NAME:ARG,ARG... where each ARG has a colon.
                let (name, list) = argument.split_once(':').unwrap_or((argument, ""));
                let values: Result<Vec<Value>, String> = if list.is_empty() {
                    Ok(Vec::new())
                } else {
                    list.split(',').map(parse_value).collect()
                };
                match values {
                    Ok(values) => instance.call_dynamic(name, &values),
                    Err(e) => Err(CallError::Engine(e)),
                }
            }
        });
        // Whether the instance had been told to stop when the call ended,
        // not later: the timer is joined afterwards.
        let timed_out = interrupter.fired();
        if let Some(timer) = timer {
            let _ = timer.join();
        }
        match &outcome {
            Ok(values) => {
                out += &format!("{step} -> ok");
                for value in values {
                    out += " ";
                    out += &show_value(value);
                }
                out += "\n";
            }
            Err(e) => {
                out += &format!("{step} -> {}\n", failure(e, timed_out));
            }
        }
        // An interrupted instance must not be used again.
        if interrupter.fired() {
            break;
        }
    }
    let host = instance.host();
    out += &format!(
        "state console={} retval={} calls={}\n",
        hex(&host.console),
        hex(&host.retval),
        host.calls
    );
    Ok(out)
}
