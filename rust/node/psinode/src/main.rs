//! `psinode-rs <database> [options]`: the command line and the config file
//! of the C++ `psinode` (`psinode-options`), then the node (`psinode::run`).
//!
//! As in the C++: `--help` and `--version` print to standard error and
//! exit with status 1; so does an error in the options. After the loggers
//! are configured an error is logged and the status is 1; a consensus
//! failure is status 1; a signal is status 0.
//!
//! Environment of this binary only (the C++ has none of them):
//! `PSINODE_RS_PRINT_CONFIG=1` prints the effective configuration as JSON
//! and exits 0 without opening anything (the differential check of the
//! options uses it); `PSINODE_RS_HELP=1` adds the options of `psinode-rs`
//! only to `--help`; `PSINODE_RS_TRACE=1` lets trace records through.

use psinode::options::{self, Environment, Outcome};
use psinode::settings::Settings;
use std::process::ExitCode;

fn set(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| !v.is_empty() && v != "0")
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let env = match Environment::of_process() {
        // PSINODE_RS_PREFIX: the installation, when the binary is not in
        // one (a build directory).
        Ok(mut env) => {
            if let Some(prefix) = std::env::var_os("PSINODE_RS_PREFIX") {
                env.prefix = prefix.into();
            }
            env
        }
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    // Must run before the config file is read: it may use these (C++ main).
    std::env::set_var("PREFIX", &env.prefix);
    std::env::set_var("PSIBASE_DATADIR", env.prefix.join("share").join("psibase"));
    let options = match options::parse(&args, &env) {
        Outcome::Help => {
            eprint!("{}", options::help_text());
            if set("PSINODE_RS_HELP") {
                eprintln!("{}", options::rust_only_help());
            }
            return ExitCode::FAILURE;
        }
        Outcome::Version => {
            eprint!("{}", options::version_text());
            return ExitCode::FAILURE;
        }
        Outcome::Error(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
        Outcome::Run(options) => options,
    };
    // The operator's word about this start (consensus_record.rs)
    psinode::consensus_record::set_skip_wait(options.skip_consensus_record_wait);
    // and the bounds of the wait it would end (config file or command line)
    psinode::consensus_record::set_wait_bounds(
        options.consensus_record_wait_min,
        options.consensus_record_wait_max,
    );
    let vm_engine = std::env::var("PSIBASE_VM_ENGINE").ok();
    let debug = std::env::var("PSIBASE_DEBUG_SERVICES").ok();
    let startup = match psinode::startup::prepare(
        &options,
        &env.current_dir,
        vm_engine.as_deref(),
        debug.as_deref(),
    ) {
        Ok(startup) => startup,
        Err(message) => {
            // The C++ logs this as an error (if a logger is configured by
            // then) and exits with status 1.
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    if set("PSINODE_RS_PRINT_CONFIG") {
        println!(
            "{}",
            psinode::startup::effective_configuration_text(&options, &startup)
        );
        return ExitCode::SUCCESS;
    }
    // With no logger configured nothing is logged, as in the C++. That is
    // what a database without a config file gets when the installation
    // has no template to copy either (a build directory with only
    // `share/psibase/packages`): said once, on standard error, so that a
    // silent node is not a puzzle. (Not in the C++.)
    if startup.config.host.loggers.sinks.is_empty() {
        eprintln!(
            "psinode: no logger is configured: nothing will be logged (no config file in the database directory, and no template at {})",
            env.config_template_path().display()
        );
    }
    // C++ `loggers::set_path(db_path); loggers::configure(vm);`
    if let Err(e) = psinode::logging::configure(&startup.config.host.loggers, &startup.root) {
        eprintln!("{}", e.0);
        return ExitCode::FAILURE;
    }
    if let Some(warning) =
        psinode::consensus_record::short_wait_warning(options.consensus_record_wait_max)
    {
        log::warn!(target: "psinode", "{warning}");
    }
    let packages = Some(env.package_path()).filter(|p| p.is_dir());
    let result = Settings::new(&options, &startup, packages).and_then(|settings| {
        match &options.rust.dump_state {
            Some(path) => psinode::run::run_dump(
                &settings,
                &startup.current_dir_join(path),
                &options.rust.dump_dbs,
            )
            .map(|()| 0),
            None => psinode::mounts::install(&options, &startup, &settings).and_then(|()| {
                // With the node-local services the HTTP server has the unix
                // sockets; without them the status endpoint does.
                let mut subsystems: Vec<Box<dyn psinode::run::Subsystem>> = Vec::new();
                if settings.packages.is_none() {
                    subsystems.push(Box::new(psinode::status::StatusEndpoint {
                        paths: settings.local_sockets.clone(),
                        test_node: options.insecure_test_mode,
                    }));
                }
                psinode::run::run(
                    &options,
                    &startup,
                    &settings,
                    &env.config_template_path(),
                    subsystems,
                )
            }),
        }
    });
    let code = match result {
        Ok(code) => code,
        Err(message) => {
            // C++ `catch (std::exception& e) { PSIBASE_LOG(generic, error) << e.what(); } return 1;`
            log::error!(target: "psinode", "{message}");
            1
        }
    };
    // The store is closed. If one of its flushes failed, in the run or at
    // the close, the process ends with the engine's exit code for that
    // (gofractally/psitri#64), and is not restarted in place.
    let code = psinode::run::flush_failed_exit(code);
    // C++ `main`, the end of its loop: a restart asked for through x-admin
    // (`POST /shutdown` with `restart`). The node has stopped and closed
    // its database; the process is replaced by a new one on the same
    // database (`admin_config.rs`).
    if code == 0 {
        if let Some(restart) = psinode::admin_config::take_restart(&startup.root.join("config")) {
            let args = psinode::admin_config::restart_arguments(&options.command_line, &restart);
            log::info!(target: "psinode", "{}", if restart.args.soft { "Soft restart (a new process, as every restart of psinode-rs)" } else { "Restart" });
            psinode::logging::shutdown();
            let program = std::env::args_os()
                .next()
                .unwrap_or_else(|| "psinode-rs".into());
            let error = psinode::admin_config::exec_restart(&program, &options.database, &args);
            eprintln!(
                "psinode: restart failed: {}: {error}",
                program.to_string_lossy()
            );
            return ExitCode::FAILURE;
        }
    }
    psinode::logging::shutdown();
    ExitCode::from(code as u8)
}
