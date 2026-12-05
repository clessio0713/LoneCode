//! Core di LoneCode.
//!
//! Contiene tre elementi fondamentali, tutti basati solo sulla libreria standard:
//! - [`EventBus`]: bus di eventi tipizzati tra componenti;
//! - [`PermissionSet`]: permessi deny-by-default (rete bloccata per impostazione predefinita);
//! - [`Plan`] e [`ConfirmationGate`]: ogni operazione importante mostra un piano
//!   e richiede conferma prima di essere eseguita.

use std::collections::HashSet;
use std::fmt;

// ---------------------------------------------------------------- Eventi

/// Evento scambiato tra i componenti dell'IDE.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    FileOpened(String),
    FileSaved(String),
    PermissionDenied {
        subject: String,
        permission: Permission,
    },
    PlanProposed(String),
    PlanConfirmed(String),
    PlanRejected(String),
}

type Handler = Box<dyn Fn(&Event) + Send>;

/// Bus di eventi sincrono con sottoscrittori.
#[derive(Default)]
pub struct EventBus {
    handlers: Vec<Handler>,
}

impl EventBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn subscribe<F>(&mut self, handler: F)
    where
        F: Fn(&Event) + Send + 'static,
    {
        self.handlers.push(Box::new(handler));
    }

    pub fn publish(&self, event: &Event) {
        for h in &self.handlers {
            h(event);
        }
    }

    pub fn subscriber_count(&self) -> usize {
        self.handlers.len()
    }
}

// -------------------------------------------------------------- Permessi

/// Permesso granulare. Nessuno è concesso per impostazione predefinita.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Permission {
    Network,
    ReadPath(String),
    WritePath(String),
    SpawnProcess,
    InstallDependencies,
}

/// Insieme di permessi concessi a un soggetto (plugin, agente, progetto).
#[derive(Debug, Default, Clone)]
pub struct PermissionSet {
    granted: HashSet<Permission>,
}

impl PermissionSet {
    /// Insieme vuoto: tutto negato.
    pub fn deny_all() -> Self {
        Self::default()
    }

    pub fn grant(&mut self, p: Permission) {
        self.granted.insert(p);
    }

    pub fn revoke(&mut self, p: &Permission) -> bool {
        self.granted.remove(p)
    }

    /// Controlla un permesso. Per i percorsi, un permesso su una cartella
    /// vale per i suoi discendenti (confronto per componenti, non per prefisso
    /// di stringa, quindi `/a/b` non copre `/a/bc`).
    pub fn is_allowed(&self, p: &Permission) -> bool {
        if self.granted.contains(p) {
            return true;
        }
        match p {
            Permission::ReadPath(path) => self.granted.iter().any(|g| match g {
                Permission::ReadPath(root) => path_within(root, path),
                _ => false,
            }),
            Permission::WritePath(path) => self.granted.iter().any(|g| match g {
                Permission::WritePath(root) => path_within(root, path),
                _ => false,
            }),
            _ => false,
        }
    }

    /// Verifica e, se negato, pubblica un evento `PermissionDenied`.
    pub fn check(&self, subject: &str, p: Permission, bus: &EventBus) -> Result<(), CoreError> {
        if self.is_allowed(&p) {
            Ok(())
        } else {
            bus.publish(&Event::PermissionDenied {
                subject: subject.to_string(),
                permission: p.clone(),
            });
            Err(CoreError::PermissionDenied(p))
        }
    }
}

/// `true` se `path` è uguale a `root` o ne è un discendente.
/// Rifiuta percorsi con componenti `..` per evitare l'uscita dalla radice.
fn path_within(root: &str, path: &str) -> bool {
    if path.split('/').any(|c| c == "..") {
        return false;
    }
    let root = root.trim_end_matches('/');
    path == root || path.starts_with(&format!("{root}/"))
}

// ------------------------------------------------------- Piano e conferma

/// Passo di un piano di lavoro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub description: String,
    /// Permessi necessari per eseguire il passo.
    pub requires: Vec<Permission>,
    /// Operazione importante: richiede conferma esplicita.
    pub important: bool,
}

/// Piano di lavoro mostrato prima di ogni operazione.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub title: String,
    pub steps: Vec<Step>,
}

impl Plan {
    pub fn needs_confirmation(&self) -> bool {
        self.steps.iter().any(|s| s.important)
    }

    /// Testo leggibile del piano, da mostrare all'utente.
    pub fn render(&self) -> String {
        let mut out = format!("Piano: {}\n", self.title);
        for (i, s) in self.steps.iter().enumerate() {
            let flag = if s.important {
                " [richiede conferma]"
            } else {
                ""
            };
            out.push_str(&format!("  {}. {}{}\n", i + 1, s.description, flag));
        }
        out
    }
}

/// Decisione dell'utente su un piano.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Approve,
    Reject,
}

/// Porta di conferma: nessun piano con passi importanti passa senza approvazione.
pub struct ConfirmationGate;

impl ConfirmationGate {
    /// Propone il piano, ottiene la decisione tramite `ask` e verifica i permessi.
    pub fn run<F>(
        plan: &Plan,
        permissions: &PermissionSet,
        subject: &str,
        bus: &EventBus,
        ask: F,
    ) -> Result<(), CoreError>
    where
        F: FnOnce(&str) -> Decision,
    {
        bus.publish(&Event::PlanProposed(plan.title.clone()));

        if plan.needs_confirmation() {
            match ask(&plan.render()) {
                Decision::Approve => bus.publish(&Event::PlanConfirmed(plan.title.clone())),
                Decision::Reject => {
                    bus.publish(&Event::PlanRejected(plan.title.clone()));
                    return Err(CoreError::PlanRejected);
                }
            }
        }

        for step in &plan.steps {
            for p in &step.requires {
                permissions.check(subject, p.clone(), bus)?;
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- Errori

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    PermissionDenied(Permission),
    PlanRejected,
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::PermissionDenied(p) => write!(f, "permesso negato: {p:?}"),
            CoreError::PlanRejected => write!(f, "piano rifiutato dall'utente"),
        }
    }
}

impl std::error::Error for CoreError {}

// ------------------------------------------------------------------ Test

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn recording_bus() -> (EventBus, Arc<Mutex<Vec<Event>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let l = Arc::clone(&log);
        let mut bus = EventBus::new();
        bus.subscribe(move |e| l.lock().unwrap().push(e.clone()));
        (bus, log)
    }

    #[test]
    fn network_denied_by_default() {
        let perms = PermissionSet::deny_all();
        assert!(!perms.is_allowed(&Permission::Network));
    }

    #[test]
    fn grant_and_revoke() {
        let mut perms = PermissionSet::deny_all();
        perms.grant(Permission::Network);
        assert!(perms.is_allowed(&Permission::Network));
        assert!(perms.revoke(&Permission::Network));
        assert!(!perms.is_allowed(&Permission::Network));
    }

    #[test]
    fn path_permission_covers_descendants_only() {
        let mut perms = PermissionSet::deny_all();
        perms.grant(Permission::ReadPath("/proj".into()));
        assert!(perms.is_allowed(&Permission::ReadPath("/proj/src/main.rs".into())));
        assert!(perms.is_allowed(&Permission::ReadPath("/proj".into())));
        assert!(!perms.is_allowed(&Permission::ReadPath("/project".into())));
        assert!(!perms.is_allowed(&Permission::WritePath("/proj/a".into())));
    }

    #[test]
    fn path_traversal_rejected() {
        let mut perms = PermissionSet::deny_all();
        perms.grant(Permission::ReadPath("/proj".into()));
        assert!(!perms.is_allowed(&Permission::ReadPath("/proj/../etc/passwd".into())));
    }

    #[test]
    fn denied_check_publishes_event() {
        let (bus, log) = recording_bus();
        let perms = PermissionSet::deny_all();
        let r = perms.check("plugin-x", Permission::Network, &bus);
        assert_eq!(r, Err(CoreError::PermissionDenied(Permission::Network)));
        assert_eq!(log.lock().unwrap().len(), 1);
    }

    fn important_plan() -> Plan {
        Plan {
            title: "Installa dipendenze".into(),
            steps: vec![Step {
                description: "cargo add serde".into(),
                requires: vec![Permission::InstallDependencies],
                important: true,
            }],
        }
    }

    #[test]
    fn rejected_plan_does_not_proceed() {
        let (bus, log) = recording_bus();
        let mut perms = PermissionSet::deny_all();
        perms.grant(Permission::InstallDependencies);
        let r = ConfirmationGate::run(&important_plan(), &perms, "agent", &bus, |_| {
            Decision::Reject
        });
        assert_eq!(r, Err(CoreError::PlanRejected));
        assert!(log
            .lock()
            .unwrap()
            .contains(&Event::PlanRejected("Installa dipendenze".into())));
    }

    #[test]
    fn approved_plan_still_needs_permissions() {
        let (bus, _log) = recording_bus();
        let perms = PermissionSet::deny_all();
        let r = ConfirmationGate::run(&important_plan(), &perms, "agent", &bus, |_| {
            Decision::Approve
        });
        assert_eq!(
            r,
            Err(CoreError::PermissionDenied(Permission::InstallDependencies))
        );
    }

    #[test]
    fn approved_plan_with_permissions_succeeds() {
        let (bus, _log) = recording_bus();
        let mut perms = PermissionSet::deny_all();
        perms.grant(Permission::InstallDependencies);
        let r = ConfirmationGate::run(&important_plan(), &perms, "agent", &bus, |_| {
            Decision::Approve
        });
        assert!(r.is_ok());
    }

    #[test]
    fn plan_render_lists_steps() {
        let text = important_plan().render();
        assert!(text.contains("1. cargo add serde"));
        assert!(text.contains("[richiede conferma]"));
    }
}
