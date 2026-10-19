//! Supervisor de processos: sobe, acompanha e derruba os serviços.

use serde::Serialize;
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::{Error, Result};

/// Um comando auxiliar (inicialização única ou parada limpa).
#[derive(Debug, Clone)]
pub struct Aux {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// Para `init`: só roda se este caminho ainda não existir.
    pub unless_exists: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct ServiceSpec {
    pub id: String,
    pub label: String,
    pub version: String,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub port: Option<u16>,
    pub log: PathBuf,
    /// Roda uma vez antes do primeiro start (ex.: criar o datadir do MySQL).
    pub init: Option<Aux>,
    /// Parada limpa (ex.: `nginx -s stop`). Sem isso, o processo é encerrado.
    pub stop: Option<Aux>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "state", content = "detail", rename_all = "lowercase")]
pub enum Status {
    Running,
    Stopped,
    /// Binário não encontrado em bin/.
    Missing,
    /// Saiu sozinho; o texto traz o código e o fim do log.
    Crashed(String),
}

struct Running {
    child: Child,
    spec: ServiceSpec,
}

#[derive(Default)]
pub struct Supervisor {
    running: HashMap<String, Running>,
    crashed: HashMap<String, String>,
}

impl Supervisor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn status(&mut self, spec: &ServiceSpec) -> Status {
        if let Some(r) = self.running.get_mut(&spec.id) {
            match r.child.try_wait() {
                Ok(None) => return Status::Running,
                Ok(Some(code)) => {
                    let msg = format!("saiu com {code}. {}", log_tail(&spec.log, 6));
                    self.running.remove(&spec.id);
                    self.crashed.insert(spec.id.clone(), msg);
                }
                Err(_) => {}
            }
        }
        if let Some(msg) = self.crashed.get(&spec.id) {
            return Status::Crashed(msg.clone());
        }
        if spec.program.is_file() {
            Status::Stopped
        } else {
            Status::Missing
        }
    }

    pub fn start(&mut self, spec: &ServiceSpec) -> Result<()> {
        if self.status(spec) == Status::Running {
            return Ok(());
        }
        self.crashed.remove(&spec.id);
        if !spec.program.is_file() {
            return Err(Error::Other(format!(
                "{}: binário não encontrado em {}",
                spec.label,
                spec.program.display()
            )));
        }

        if let Some(init) = &spec.init {
            let needed = init.unless_exists.as_ref().is_none_or(|p| !p.exists());
            if needed {
                let ok = command(&init.program, &init.args, &spec.env)
                    .stdout(log_file(&spec.log)?)
                    .stderr(log_file(&spec.log)?)
                    .status()
                    .map_err(|e| Error::io(&init.program, e))?;
                if !ok.success() {
                    return Err(Error::Other(format!(
                        "{}: a inicialização falhou ({ok}). {}",
                        spec.label,
                        log_tail(&spec.log, 6)
                    )));
                }
            }
        }

        let mut child = command(&spec.program, &spec.args, &spec.env)
            .stdout(log_file(&spec.log)?)
            .stderr(log_file(&spec.log)?)
            .spawn()
            .map_err(|e| Error::io(&spec.program, e))?;

        // Erros de configuração ou porta ocupada aparecem logo.
        std::thread::sleep(Duration::from_millis(400));
        if let Ok(Some(code)) = child.try_wait() {
            return Err(Error::Other(format!(
                "{} não subiu ({code}). {}",
                spec.label,
                log_tail(&spec.log, 6)
            )));
        }
        self.running.insert(
            spec.id.clone(),
            Running {
                child,
                spec: spec.clone(),
            },
        );
        Ok(())
    }

    pub fn stop(&mut self, id: &str) {
        self.crashed.remove(id);
        let Some(mut r) = self.running.remove(id) else {
            return;
        };
        if let Some(stop) = &r.spec.stop {
            let _ = command(&stop.program, &stop.args, &r.spec.env)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let deadline = Instant::now() + Duration::from_secs(8);
            while Instant::now() < deadline {
                if let Ok(Some(_)) = r.child.try_wait() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        kill_tree(&mut r.child);
    }

    pub fn stop_all(&mut self) {
        let ids: Vec<String> = self.running.keys().cloned().collect();
        for id in ids {
            self.stop(&id);
        }
    }

    pub fn running_ids(&self) -> Vec<String> {
        self.running.keys().cloned().collect()
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        self.stop_all();
    }
}

fn command(program: &Path, args: &[String], env: &[(String, String)]) -> Command {
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null());
    for (k, v) in env {
        cmd.env(k, v);
    }
    if let Some(dir) = program.parent() {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Mata o processo e os filhos dele. No Windows os workers do nginx herdam
/// o socket da porta 80: matar só o processo principal deixa um worker
/// órfão respondendo com a configuração antiga.
fn kill_tree(child: &mut Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn log_file(path: &Path) -> Result<std::fs::File> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| Error::io(path, e))
}

pub fn log_tail(path: &Path, lines: usize) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let all: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = all.len().saturating_sub(lines);
    let tail = all[start..].join(" | ");
    if tail.is_empty() {
        format!("Veja {}", path.display())
    } else {
        format!("Log: {tail}")
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn spec(dir: &Path, program: &str, args: &[&str]) -> ServiceSpec {
        ServiceSpec {
            id: "t".into(),
            label: "Teste".into(),
            version: "1".into(),
            program: PathBuf::from(program),
            args: args.iter().map(|s| s.to_string()).collect(),
            env: vec![],
            port: None,
            log: dir.join("t.log"),
            init: None,
            stop: None,
        }
    }

    #[test]
    fn sobe_acompanha_e_derruba() {
        let dir = tempfile::tempdir().unwrap();
        let s = spec(dir.path(), "/bin/sleep", &["30"]);
        let mut sup = Supervisor::new();
        assert_eq!(sup.status(&s), Status::Stopped);
        sup.start(&s).unwrap();
        assert_eq!(sup.status(&s), Status::Running);
        sup.stop("t");
        assert_eq!(sup.status(&s), Status::Stopped);
    }

    #[test]
    fn detecta_falha_imediata() {
        let dir = tempfile::tempdir().unwrap();
        let s = spec(dir.path(), "/bin/sh", &["-c", "echo porta ocupada >&2; exit 3"]);
        let err = Supervisor::new().start(&s).unwrap_err().to_string();
        assert!(err.contains("porta ocupada"), "{err}");
    }

    #[test]
    fn binario_ausente() {
        let dir = tempfile::tempdir().unwrap();
        let s = spec(dir.path(), "/nao/existe", &[]);
        assert_eq!(Supervisor::new().status(&s), Status::Missing);
    }
}

#[cfg(all(test, windows))]
mod tests_windows {
    use super::*;

    fn alive(pid: u32) -> bool {
        let out = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).contains(&pid.to_string())
    }

    /// PID do primeiro filho de `parent` (o ping lançado pelo cmd).
    fn child_of(parent: u32) -> Option<u32> {
        let out = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!("(Get-CimInstance Win32_Process -Filter 'ParentProcessId={parent}').ProcessId"),
            ])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).lines().find_map(|l| l.trim().parse().ok())
    }

    #[test]
    fn derruba_os_filhos_junto() {
        let mut child = Command::new("cmd")
            .args(["/c", "ping -n 60 127.0.0.1 >nul"])
            .spawn()
            .unwrap();
        let mut grandchild = None;
        for _ in 0..50 {
            grandchild = child_of(child.id());
            if grandchild.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let grandchild = grandchild.expect("o cmd não lançou o ping");

        kill_tree(&mut child);
        assert!(!alive(grandchild), "o processo filho ficou órfão");
    }
}
