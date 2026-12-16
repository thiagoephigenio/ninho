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
    /// Vazio: um processo com `args`. Senão, um processo por item, com
    /// `args` + os argumentos do item (ex.: um php-cgi por porta). O
    /// serviço só conta como rodando enquanto todos estiverem vivos.
    pub instances: Vec<Vec<String>>,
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

impl ServiceSpec {
    /// Argumentos de cada processo do serviço.
    fn process_args(&self) -> Vec<Vec<String>> {
        if self.instances.is_empty() {
            return vec![self.args.clone()];
        }
        self.instances
            .iter()
            .map(|extra| self.args.iter().chain(extra).cloned().collect())
            .collect()
    }
}

struct Running {
    children: Vec<Child>,
    spec: ServiceSpec,
}

impl Running {
    /// Código de saída do primeiro processo que morreu, se algum morreu.
    fn exited(&mut self) -> Option<std::process::ExitStatus> {
        self.children.iter_mut().find_map(|c| c.try_wait().ok().flatten())
    }

    fn kill_all(&mut self) {
        for c in &mut self.children {
            kill_tree(c);
        }
    }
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
            match r.exited() {
                None => return Status::Running,
                Some(code) => {
                    // Um processo caiu: derruba os outros para o estado ficar claro.
                    let msg = format!("saiu com {code}. {}", log_tail(&spec.log, 6));
                    r.kill_all();
                    self.running.remove(&spec.id);
                    self.crashed.insert(spec.id.clone(), msg);
                }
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

        let mut r = Running {
            children: vec![],
            spec: spec.clone(),
        };
        for args in spec.process_args() {
            let spawned = log_file(&spec.log).and_then(|out| {
                let err = log_file(&spec.log)?;
                command(&spec.program, &args, &spec.env)
                    .stdout(out)
                    .stderr(err)
                    .spawn()
                    .map_err(|e| Error::io(&spec.program, e))
            });
            match spawned {
                Ok(child) => r.children.push(child),
                Err(e) => {
                    r.kill_all();
                    return Err(e);
                }
            }
        }

        // Erros de configuração ou porta ocupada aparecem logo.
        std::thread::sleep(Duration::from_millis(400));
        if let Some(code) = r.exited() {
            r.kill_all();
            return Err(Error::Other(format!(
                "{} não subiu ({code}). {}",
                spec.label,
                log_tail(&spec.log, 6)
            )));
        }
        self.running.insert(spec.id.clone(), r);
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
                if r.children.iter_mut().all(|c| matches!(c.try_wait(), Ok(Some(_)))) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        r.kill_all();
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
            instances: vec![],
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
    fn varios_processos_no_mesmo_servico() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = spec(dir.path(), "/bin/sleep", &[]);
        s.instances = vec![vec!["30".into()], vec!["31".into()], vec!["32".into()]];
        let mut sup = Supervisor::new();
        sup.start(&s).unwrap();
        assert_eq!(sup.running["t"].children.len(), 3);
        assert_eq!(sup.status(&s), Status::Running);
        sup.stop("t");
        assert_eq!(sup.status(&s), Status::Stopped);
    }

    #[test]
    fn um_processo_que_cai_derruba_o_servico() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = spec(dir.path(), "/bin/sh", &["-c"]);
        s.instances = vec![vec!["sleep 30".into()], vec!["sleep 1; exit 4".into()]];
        let mut sup = Supervisor::new();
        sup.start(&s).unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        assert!(matches!(sup.status(&s), Status::Crashed(_)));
    }

    #[test]
    fn falha_imediata_de_um_processo_nao_deixa_os_outros() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = spec(dir.path(), "/bin/sh", &["-c"]);
        s.instances = vec![vec!["sleep 30".into()], vec!["exit 3".into()]];
        let mut sup = Supervisor::new();
        assert!(sup.start(&s).is_err());
        assert!(sup.running_ids().is_empty());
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
    fn varios_processos_sobem_e_caem_juntos() {
        let dir = tempfile::tempdir().unwrap();
        let s = ServiceSpec {
            id: "w".into(),
            label: "Workers".into(),
            version: "1".into(),
            program: PathBuf::from(r"C:\Windows\System32\cmd.exe"),
            args: vec!["/c".into()],
            instances: (0..3).map(|_| vec!["ping -n 60 127.0.0.1 >nul".into()]).collect(),
            env: vec![],
            port: None,
            log: dir.path().join("w.log"),
            init: None,
            stop: None,
        };
        let mut sup = Supervisor::new();
        sup.start(&s).unwrap();
        let pids: Vec<u32> = sup.running["w"].children.iter().map(|c| c.id()).collect();
        assert_eq!(pids.len(), 3);
        assert_eq!(sup.status(&s), Status::Running);
        sup.stop("w");
        for pid in pids {
            assert!(!alive(pid), "processo {pid} ficou vivo");
        }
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
