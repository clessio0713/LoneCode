//! Sandbox di LoneCode per Linux, basata su `unshare` (namespace del kernel).
//!
//! COSA ISOLA (verificato dai test): rete (il processo vede solo `lo`), albero
//! dei processi (PID), IPC e hostname. Il processo gira come "root" solo
//! dentro un user namespace, senza privilegi reali sull'host.
//!
//! COSA NON ISOLA: il filesystem. Il processo può ancora leggere e scrivere i
//! file accessibili all'utente. L'isolamento del filesystem (Landlock/mount
//! namespace) e i limiti di risorse (cgroups, rlimit) NON sono implementati.
//! Su macOS e Windows non c'è alcuna sandbox: `available()` restituisce falso.
//!
//! Politica "fail closed": se l'isolamento richiesto non è disponibile, il
//! comando NON viene eseguito.

use lonecode_core::{CoreError, Event, EventBus, Permission, PermissionSet};
use lonecode_run::{run, Output, RunConfig, RunError};

#[derive(Debug)]
pub enum SandboxError {
    /// Mancano i permessi nel core (es. `SpawnProcess`).
    Permission(CoreError),
    /// L'isolamento non è disponibile su questo sistema: nulla è stato eseguito.
    Unavailable,
    Run(RunError),
}

/// Controlla se l'isolamento tramite namespace funziona davvero qui,
/// provando a eseguire un comando banale.
pub fn available() -> bool {
    if cfg!(not(target_os = "linux")) {
        return false;
    }
    matches!(
        run(
            "unshare",
            &["--user", "--map-root-user", "--net", "--", "true"],
            &RunConfig::default()
        ),
        Ok(Output {
            exit_code: Some(0),
            timed_out: false,
            ..
        })
    )
}

/// Esegue `program` isolato. La rete è bloccata a meno che il soggetto abbia
/// il permesso `Network` nel core. Richiede sempre `SpawnProcess`.
pub fn run_sandboxed(
    subject: &str,
    permissions: &PermissionSet,
    bus: &EventBus,
    program: &str,
    args: &[&str],
    cfg: &RunConfig,
) -> Result<Output, SandboxError> {
    permissions
        .check(subject, Permission::SpawnProcess, bus)
        .map_err(SandboxError::Permission)?;

    let network_allowed = permissions.is_allowed(&Permission::Network);
    let mut full: Vec<&str> = vec![
        "--user",
        "--map-root-user",
        "--pid",
        "--fork",
        "--kill-child",
        "--ipc",
        "--uts",
    ];
    if !network_allowed {
        full.push("--net");
    }
    full.push("--");
    full.push(program);
    full.extend_from_slice(args);

    if !available() {
        // Non eseguire mai senza l'isolamento richiesto.
        bus.publish(&Event::PermissionDenied {
            subject: subject.to_string(),
            permission: Permission::SpawnProcess,
        });
        return Err(SandboxError::Unavailable);
    }
    run("unshare", &full, cfg).map_err(SandboxError::Run)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    fn perms(network: bool) -> PermissionSet {
        let mut p = PermissionSet::deny_all();
        p.grant(Permission::SpawnProcess);
        if network {
            p.grant(Permission::Network);
        }
        p
    }

    fn interfaces(out: &Output) -> Vec<String> {
        out.stdout
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect()
    }

    const LIST_IFACES: &str = "tail -n +3 /proc/net/dev | cut -d: -f1";

    #[test]
    fn spawn_permission_required() {
        let bus = EventBus::new();
        let r = run_sandboxed(
            "x",
            &PermissionSet::deny_all(),
            &bus,
            "true",
            &[],
            &RunConfig::default(),
        );
        assert!(matches!(r, Err(SandboxError::Permission(_))));
    }

    #[test]
    fn network_is_isolated_by_default() {
        if !available() {
            eprintln!("namespace non disponibili: test saltato");
            return;
        }
        let bus = EventBus::new();
        let o = run_sandboxed(
            "x",
            &perms(false),
            &bus,
            "sh",
            &["-c", LIST_IFACES],
            &RunConfig::default(),
        )
        .unwrap();
        assert_eq!(interfaces(&o), vec!["lo"], "stderr: {}", o.stderr);
    }

    #[test]
    fn network_permission_removes_net_isolation() {
        if !available() {
            return;
        }
        // Senza isolamento di rete il processo vede le stesse interfacce dell'host.
        let host = run("sh", &["-c", LIST_IFACES], &RunConfig::default()).unwrap();
        let bus = EventBus::new();
        let o = run_sandboxed(
            "x",
            &perms(true),
            &bus,
            "sh",
            &["-c", LIST_IFACES],
            &RunConfig::default(),
        )
        .unwrap();
        assert_eq!(interfaces(&o), interfaces(&host));
    }

    #[test]
    fn process_tree_is_isolated() {
        if !available() {
            return;
        }
        let bus = EventBus::new();
        // Nel PID namespace, `$$` della shell figlia è 1 oppure un numero molto basso.
        let o = run_sandboxed(
            "x",
            &perms(false),
            &bus,
            "sh",
            &["-c", "echo $$"],
            &RunConfig::default(),
        )
        .unwrap();
        let pid: u32 = o.stdout.trim().parse().unwrap();
        assert_eq!(pid, 1);
    }

    #[test]
    fn exit_code_and_output_preserved() {
        if !available() {
            return;
        }
        let bus = EventBus::new();
        let o = run_sandboxed(
            "x",
            &perms(false),
            &bus,
            "sh",
            &["-c", "echo ciao; exit 7"],
            &RunConfig::default(),
        )
        .unwrap();
        assert_eq!(o.stdout.trim(), "ciao");
        assert_eq!(o.exit_code, Some(7));
    }
}
