//! A transaction has one instance per service, even on callbacks and nested
//! re-entry. No network, filesystem, clocks, signer or ambient host objects.
use crate::{
    db::{Bucket, Handles, Rows},
    kit,
};
use psibase::{account, AccountNumber as Account, Action, MethodNumber as Method};
use std::{collections::BTreeMap, rc::Rc};
use wasmi::{
    AsContextMut, Caller, Config, Engine, Error, Instance, Linker, Memory, Store, StoreContextMut,
    StoreLimits, StoreLimitsBuilder,
};

type R<T> = Result<T, Error>;
type C<'a> = Caller<'a, Host>;
fn bad(e: impl ToString) -> Error {
    Error::new(e.to_string())
}

pub struct Runtime {
    engine: Engine,
    modules: kit::Modules,
    linker: Linker<Host>,
}
#[derive(Clone, Default)]
pub struct Chain {
    pub rows: Rows,
    pub clock: u32,
    pub count: u32,
}
#[derive(Default)]
struct Frame {
    service: u64,
    result: Vec<u8>,
    value: Vec<u8>,
    imported: Vec<Bucket>,
    exported: Vec<Bucket>,
}
struct Host {
    vm: Rc<Runtime>,
    state: Chain,

    limits: StoreLimits,
    instances: BTreeMap<u64, Instance>,
    handles: BTreeMap<u64, Handles>,
    current: Frame,
    depth: usize,
    in_alloc: bool,
    sequence_taken: u32,
    traffic: usize,
    execution: Execution,
    rpc: bool,
}
#[derive(Default)]
pub struct Execution {
    pub trace: Vec<String>,
    pub events: Vec<(u64, u32, Vec<u8>)>,
    pub rets: Vec<Vec<u8>>,
    pub rejected: Option<String>,
}
impl Runtime {
    pub fn new(install: &[crate::script::Install]) -> Result<Rc<Self>, String> {
        let mut cfg = Config::default();
        cfg.wasm_wide_arithmetic(true).consume_fuel(true);
        let engine = Engine::new(&cfg);
        let mut modules = kit::load(&engine)?;
        for deploy in install {
            let id = Account::from_exact(&deploy.account)
                .map_err(|e| e.to_string())?
                .value;
            if id == 0 || deploy.account.len() > 63 || modules.contains_key(&id) {
                return Err("Install under a new, non-empty service account.".into());
            }
            let bytes = psio::from_hex(&deploy.wasm).map_err(|e| e.to_string())?;
            if psio::to_hex_lower(psibase::sha256(&bytes)) != deploy.sha256 {
                return Err(format!(
                    "{} does not match its pinned hash.",
                    deploy.account
                ));
            }
            wasmi::Module::validate(&engine, &bytes).map_err(|e| e.to_string())?;
            let module = wasmi::Module::new(&engine, kit::expose_memory(&bytes)?)
                .map_err(|e| format!("{}: {e}", deploy.account))?;
            modules.insert(id, module);
        }
        let linker = linker(&engine).map_err(|e| e.to_string())?;
        Ok(Rc::new(Self {
            engine,
            modules,
            linker,
        }))
    }
    #[cfg(feature = "live")]
    pub fn live(project: &[(String, Vec<u8>)], replace_tickets: bool) -> Result<Rc<Self>, String> {
        let mut runtime = Self::new(&[])?;
        let vm = Rc::get_mut(&mut runtime).ok_or("Runtime already shared")?;
        kit::extend(&vm.engine, &mut vm.modules)?;
        if !project.is_empty() {
            use wasmi::{
                FuncType,
                ValType::{I32, I64},
            };
            for (name, bytes) in project {
                let id = Account::from_exact(name).map_err(|e| e.to_string())?.value;
                if replace_tickets {
                    if !matches!(name.as_str(), "tickets" | "tickets+1" | "verify-tkt")
                        || !vm.modules.contains_key(&id)
                    {
                        return Err("Unsupported replacement".into());
                    }
                } else if id == 0 || vm.modules.contains_key(&id) {
                    return Err(format!("Reserved service account: {name}"));
                }
                // Validate the supplied binary before adding any execution-only
                // memory export. Code identities always refer to the original.
                wasmi::Module::validate(&vm.engine, bytes).map_err(|e| format!("{name}: {e}"))?;
                let module = wasmi::Module::new(&vm.engine, kit::expose_memory(bytes)?)
                    .map_err(|e| format!("{name}: {e}"))?;
                for (method, ty) in [
                    ("start", FuncType::new([I64], [])),
                    ("called", FuncType::new([I64, I64, I64, I32, I32], [])),
                    ("psibase_alloc", FuncType::new([I32], [I32])),
                ] {
                    if module.get_export(method).as_ref().and_then(|e| e.func()) != Some(&ty) {
                        return Err(format!("{name}: invalid service export {method}"));
                    }
                }
                if let Some(bad) = module
                    .imports()
                    .find(|i| i.module() != "env" || i.ty().func().is_none())
                {
                    return Err(format!(
                        "{name}: unsupported import {}.{}",
                        bad.module(),
                        bad.name()
                    ));
                }
                vm.modules.insert(id, module);
            }
        }
        Ok(runtime)
    }

    /// Migrate only the private VM that will run a project built by this
    /// checkout. The old native replay always keeps its own Transact binary.
    pub fn upgrade_transact(
        self: &mut Rc<Self>,
        state: &mut Chain,
        manifest: &mut serde_json::Value,
        replace_tickets: bool,
    ) -> Result<(), String> {
        let bytes = include_bytes!(
            "../../../../../rust/node/psinode-native/tests/data/transact-service.wasm"
        );
        let vm = Rc::get_mut(self).ok_or("Runtime already shared")?;
        let module = wasmi::Module::new(&vm.engine, kit::expose_memory(bytes)?)
            .map_err(|e| format!("transact: {e}"))?;
        vm.modules.insert(account!("transact").value, module);
        let services = manifest["services"]
            .as_array_mut()
            .ok_or("Missing services")?;
        let entry = services
            .iter_mut()
            .find(|s| s["account"] == "transact")
            .ok_or("Missing Transact")?;
        *entry = serde_json::json!({
            "account":"transact","source":"sdk","kitSha256":entry["sha256"],
            "sha256":psio::to_hex_lower(psibase::sha256(bytes)), "size":bytes.len()
        });
        if !replace_tickets {
            // The historical Tickets service calls getTransaction and cannot
            // decode the new header. Never run it under a different ABI.
            for name in ["tickets", "tickets+1", "verify-tkt"] {
                let id = Account::from_exact(name).map_err(|e| e.to_string())?;
                vm.modules.remove(&id.value);
                services.retain(|s| s["account"] != name);
            }
        }
        // The chain keeps recent block IDs outside the new summary. Have
        // the actual Transact service create its own block-number row.
        let key = psio::to_key(&(account!("transact"), 2u16, 0u8));
        state.rows.remove(&(0, key));
        let start = Action {
            sender: Account::default(),
            service: account!("transact"),
            method: Method::from_name("startBlock"),
            rawData: psio::to_pssz(&()),
        };
        if let Some(reason) = self.transact(state, &[start])?.rejected {
            return Err(format!("Could not start SDK Transact: {reason}"));
        }
        Ok(())
    }
    pub fn transact(
        self: &Rc<Self>,
        chain: &mut Chain,
        actions: &[Action],
    ) -> Result<Execution, String> {
        let host = Host {
            vm: self.clone(),
            state: chain.clone(),
            limits: StoreLimitsBuilder::new()
                .memory_size(32 << 20)
                .instances(24)
                .table_elements(65536)
                .build(),
            instances: Default::default(),
            handles: Default::default(),
            current: Default::default(),
            sequence_taken: 0,
            traffic: 0,
            depth: 0,
            in_alloc: false,
            execution: Default::default(),
            rpc: cfg!(feature = "live")
                && actions.len() == 1
                && actions[0].sender == account!("http")
                && actions[0].method == Method::from_name("serveSys"),
        };
        let mut s = Store::new(&self.engine, host);
        s.limiter(|h| &mut h.limits);
        s.set_fuel(500_000_000).map_err(|e| e.to_string())?;
        for a in actions {
            match invoke(
                s.as_context_mut(),
                a.sender.value,
                a.service.value,
                a.method.value,
                &a.rawData,
            ) {
                Ok(ret) => s.data_mut().execution.rets.push(ret.value),
                Err(err) => {
                    let h = s.into_data();
                    if h.execution.rejected.is_none() {
                        return Err(format!("{err} at {}", h.execution.trace.join(" → ")));
                    }
                    return Ok(h.execution);
                }
            }
        }
        let h = s.into_data();
        *chain = h.state;
        Ok(h.execution)
    }
}

fn invoke(
    mut s: StoreContextMut<'_, Host>,
    sender: u64,
    id: u64,
    method: u64,
    args: &[u8],
) -> R<Frame> {
    if s.data().depth >= 20 || s.data().execution.trace.len() >= 2000 {
        return Err(bad("service call limit"));
    }
    let name = Account::new(id);
    let method_name = Method::new(method);
    s.data_mut()
        .execution
        .trace
        .push(if id == account!("transact").value && method == 0 {
            "transact.processTransaction".into()
        } else {
            format!("{name}.{method_name}")
        });
    // The on-chain HTTP service calls the node-local XHttp service to
    // discover the root configured on this node. Only that call is hosted.
    #[cfg(feature = "live")]
    if sender == account!("http").value
        && id == account!("x-http").value
        && method_name == Method::from_name("rootHost")
        && s.data().current.service == sender
        && s.data()
            .vm
            .modules
            .contains_key(&account!("tokens+1").value)
    {
        return Ok(Frame {
            value: psio::to_pssz(&"psibase.io".to_string()),
            ..Frame::default()
        });
    }
    let old = std::mem::replace(
        &mut s.data_mut().current,
        Frame {
            service: id,
            ..Default::default()
        },
    );
    s.data_mut().depth += 1;
    let instance = if let Some(inst) = s.data().instances.get(&id) {
        *inst
    } else {
        let vm = s.data().vm.clone();
        let module = vm
            .modules
            .get(&id)
            .ok_or_else(|| bad(format!("No module for {name}")))?;
        let inst = vm.linker.instantiate_and_start(&mut s, module)?;
        s.data_mut().handles.insert(id, Handles::default());
        s.data_mut().instances.insert(id, inst);
        inst.get_typed_func::<u64, ()>(&s, "start")?
            .call(&mut s, id)?;
        inst
    };
    let ptr = if args.is_empty() {
        0
    } else {
        let ptr = instance
            .get_typed_func::<u32, u32>(&s, "psibase_alloc")?
            .call(&mut s, args.len() as u32)?;
        instance
            .get_memory(&s, "memory")
            .ok_or_else(|| bad("No memory"))?
            .write(&mut s, ptr as usize, args)
            .map_err(bad)?;
        ptr
    };
    if sender == 0 && id == account!("transact").value && method == 0 && s.data().depth == 1 {
        instance
            .get_typed_func::<(u32, u32), ()>(&s, "processTransaction")?
            .call(&mut s, (ptr, args.len() as u32))?;
    } else {
        instance
            .get_typed_func::<(u64, u64, u64, u32, u32), ()>(&s, "called")?
            .call(&mut s, (sender, id, method, ptr, args.len() as u32))?;
    }
    s.data_mut().depth -= 1;
    Ok(std::mem::replace(&mut s.data_mut().current, old))
}

fn memory(c: &C) -> R<Memory> {
    c.get_export("memory")
        .and_then(|e| e.into_memory())
        .ok_or_else(|| bad("missing service memory"))
}
fn read(c: &C, p: u32, n: u32) -> R<Vec<u8>> {
    let end = p.checked_add(n).ok_or_else(|| bad("bad memory span"))?;
    Ok(memory(c)?
        .data(c)
        .get(p as usize..end as usize)
        .ok_or_else(|| bad("bad memory span"))?
        .to_vec())
}
fn deliver(c: &mut C, bytes: &[u8], d: u32, n: i32, offset: u32) -> R<i64> {
    let full = bytes.len() as i64;
    let data = bytes.get(offset as usize..).unwrap_or_default();
    let count = if n == 0 {
        data.len()
    } else {
        data.len().min(n.unsigned_abs() as usize)
    };
    if n > 0 {
        let end = d
            .checked_add(n as u32)
            .ok_or_else(|| bad("bad destination"))?;
        let dest = memory(c)?
            .data_mut(c)
            .get_mut(d as usize..end as usize)
            .ok_or_else(|| bad("bad destination"))?;
        dest[..count].copy_from_slice(&data[..count]);
        return Ok(full);
    }
    if d != 0 {
        return Err(bad("nonzero destination with no buffer"));
    }
    if count == 0 {
        return Ok(full << 32);
    }
    let alloc = c
        .get_export("psibase_alloc")
        .and_then(|v| v.into_func())
        .ok_or_else(|| bad("missing alloc"))?
        .typed::<u32, u32>(&*c)?;
    c.data_mut().in_alloc = true;
    let p = alloc.call(&mut *c, count as u32)?;
    c.data_mut().in_alloc = false;
    memory(c)?
        .write(c, p as usize, &data[..count])
        .map_err(bad)?;
    Ok((full << 32) | i64::from(p))
}
fn charge(h: &mut Host, n: u32) -> R<()> {
    h.traffic = h.traffic.saturating_add(n as usize).saturating_add(32);
    if h.traffic > 2 << 20 {
        return Err(bad("transaction byte limit"));
    }
    Ok(())
}
fn buckets(h: &mut Host) -> R<(&mut Handles, &mut Rows)> {
    if h.in_alloc {
        return Err(bad("database operation in allocator"));
    }
    Ok((
        h.handles
            .get_mut(&h.current.service)
            .ok_or_else(|| bad("unknown instance"))?,
        &mut h.state.rows,
    ))
}
fn linker(engine: &Engine) -> R<Linker<Host>> {
    let mut l = Linker::new(engine);
    macro_rules! abi {
        ($name:literal, $f:expr) => {
            l.func_wrap("env", $name, $f).map_err(bad)?
        };
    }
    // The observer receives a temporary read-only window on this call's
    // linear memory. No wider host state or chain handle crosses the ABI.
    #[cfg(all(feature = "debug-hooks", target_arch = "wasm32"))]
    abi!("__pside_debug", |c: C, site: i32, reg: i32, bits: i64| -> R<()> {
        #[link(wasm_import_module = "pside")]
        unsafe extern "C" {
            fn observe(site: i32, reg: i32, bits: i64, ptr: *const u8, len: usize);
        }
        let data = memory(&c)?.data(&c);
        // SAFETY: the observer only reads these bytes synchronously.
        unsafe { observe(site, reg, bits, data.as_ptr(), data.len()) };
        Ok(())
    });
    // Rust's WASI shim can import this even when the service never reads
    // a wall clock. Match the node's refusal in deterministic execution.
    abi!("clockTimeGet", |_id: u32, _time: u32| -> R<i32> {
        Err(bad("clockGetTime cannot be called in a deterministic context"))
    });
    // HTTP imports these for session mutation. RPCs must never enter
    // a subjective transaction in the browser chain.
    #[cfg(feature = "live")]
    abi!("checkoutSubjective", || -> R<()> {
        Err(bad("No subjective transactions"))
    });
    #[cfg(feature = "live")]
    abi!("commitSubjective", || -> R<i32> {
        Err(bad("No subjective transactions"))
    });
    abi!("abortMessage", |mut c: C, p: u32, n: u32| -> R<()> {
        if n > 4096 {
            return Err(bad("oversized abort"));
        }
        let reason = String::from_utf8_lossy(&read(&c, p, n)?).into_owned();
        c.data_mut().execution.rejected = Some(reason.clone());
        Err(bad(reason))
    });
    abi!("setRetval", |mut c: C, p: u32, n: u32| -> R<()> {
        charge(c.data_mut(), n)?;
        let data = read(&c, p, n)?;
        c.data_mut().current.value = data;
        c.data_mut().current.result.clear();
        Ok(())
    });
    abi!("getResult", |mut c: C,
                       d: u32,
                       n: i32,
                       offset: u32|
     -> R<i64> {
        let data = c.data().current.result.clone();
        deliver(&mut c, &data, d, n, offset)
    });
    abi!("call", |mut c: C,
                  sender: u64,
                  id: u64,
                  method: u64,
                  p: u32,
                  n: u32,
                  flags: u64,
                  d: u32,
                  size: i32|
     -> R<i64> {
        if (sender != c.data().current.service
            && c.data().current.service != account!("transact").value)
            || flags != 0
            || c.data().in_alloc
        {
            return Err(bad("invalid nested sender or flags"));
        }
        charge(c.data_mut(), n)?;
        let args = read(&c, p, n)?;
        let f = invoke(c.as_context_mut(), sender, id, method, &args)?;
        let res = deliver(&mut c, &f.value, d, size, 0)?;
        c.data_mut().current.imported = f.exported;
        c.data_mut().current.result = f.value;
        Ok(res)
    });
    abi!("kvOpen", |mut c: C,
                    db: u32,
                    p: u32,
                    n: u32,
                    m: u32|
     -> R<u32> {
        if !(c.data().current.service == account!("db").value
            && (db == 0
                || db == 1 && if c.data().rpc { m == 1 } else { m == 2 }
                || db == 2 && m == 1))
        {
            return Err(bad(format!("forbidden kvOpen {db} mode {m}")));
        }
        let prefix = read(&c, p, n)?;
        buckets(c.data_mut())?.0.open(db, prefix, m).map_err(bad)
    });
    abi!("kvOpenAt", |mut c: C,
                      h: u32,
                      p: u32,
                      n: u32,
                      m: u32|
     -> R<u32> {
        let prefix = read(&c, p, n)?;
        buckets(c.data_mut())?.0.open_at(h, prefix, m).map_err(bad)
    });
    abi!("kvClose", |mut c: C, h: u32| -> R<()> {
        buckets(c.data_mut())?.0.close(h).map_err(bad)
    });
    abi!("exportHandles", |mut c: C, p: u32, n: u32| -> R<()> {
        let list = read(&c, p, n)?;
        let handles = buckets(c.data_mut())?.0.export(&list).map_err(bad)?;
        c.data_mut().current.exported = handles;
        Ok(())
    });
    abi!("importHandles", |mut c: C, d: u32, n: i32| -> R<i64> {
        let handles = std::mem::take(&mut c.data_mut().current.imported);
        let data = buckets(c.data_mut())?.0.import(handles).map_err(bad)?;
        let res = deliver(&mut c, &data, d, n, 0)?;
        c.data_mut().current.result = data;
        Ok(res)
    });
    abi!("kvGet", |mut c: C,
                   h: u32,
                   p: u32,
                   n: u32,
                   d: u32,
                   size: i32,
                   offset: u32|
     -> R<i64> {
        let key = read(&c, p, n)?;
        let (b, r) = buckets(c.data_mut())?;
        match b.get(r, h, &key).map_err(bad)? {
            Some(v) => deliver(&mut c, &v, d, size, offset),
            None => Ok(-1),
        }
    });
    abi!("kvPut", |mut c: C,
                   h: u32,
                   p: u32,
                   n: u32,
                   v: u32,
                   m: u32,
                   flags: u32|
     -> R<i64> {
        charge(c.data_mut(), m)?;
        let key = read(&c, p, n)?;
        let value = read(&c, v, m)?;
        let (b, r) = buckets(c.data_mut())?;
        b.put(r, h, &key, &value, flags).map_err(bad)
    });
    abi!("kvRemove", |mut c: C, h: u32, p: u32, n: u32| -> R<()> {
        let key = read(&c, p, n)?;
        let (b, r) = buckets(c.data_mut())?;
        b.remove(r, h, &key).map_err(bad)
    });
    abi!("kvRemoveRange", |mut c: C,
                           h: u32,
                           p: u32,
                           n: u32,
                           q: u32,
                           m: u32,
                           flags: u32,
                           limit: u32|
     -> R<i64> {
        let lo = read(&c, p, n)?;
        let hi = read(&c, q, m)?;
        let (b, r) = buckets(c.data_mut())?;
        b.remove_range(r, h, &lo, &hi, flags, limit).map_err(bad)
    });
    abi!("kvScan", |mut c: C,
                    h: u32,
                    p: u32,
                    n: u32,
                    q: u32,
                    m: u32,
                    flags: u32,
                    d: u32,
                    size: i32,
                    limit: u32,
                    max: u32|
     -> R<i64> {
        let lo = read(&c, p, n)?;
        let hi = read(&c, q, m)?;
        let (b, r) = buckets(c.data_mut())?;
        let data = b
            .scan(r, h, &lo, &hi, flags, size, limit, max)
            .map_err(bad)?;
        deliver(&mut c, &data, d, size, 0)
    });
    // The fixture has resource monitoring disabled. Its contracts may read
    // the window counters but do not charge for differences.
    abi!("kvGetStorageUsage", |mut c: C,
                               d: u32,
                               size: i32|
     -> R<i64> {
        if c.data().current.service != account!("transact").value {
            return Err(bad("storage counters require privilege"));
        }
        deliver(
            &mut c,
            &psio::to_pssz(&psibase::StorageUsage::default()),
            d,
            size,
            0,
        )
    });
    abi!("getSequence", |mut c: C| -> R<u64> {
        if c.data().sequence_taken >= 1024 {
            return Err(bad("transaction sequence limit"));
        }
        c.data_mut().sequence_taken += 1;
        let state = &mut c.data_mut().state;
        if state.count >= 1 << 24 {
            return Err(bad("block sequence limit"));
        }
        let result = (u64::from(state.clock) << 32) | u64::from(state.count);
        state.count += 1;
        Ok(result)
    });
    abi!("emitEvent", |mut c: C,
                       kind: u32,
                       p: u32,
                       n: u32|
     -> R<()> {
        charge(c.data_mut(), n)?;
        let service = c.data().current.service;
        let bytes = read(&c, p, n)?;
        c.data_mut().execution.events.push((service, kind, bytes));
        Ok(())
    });
    Ok(l)
}
