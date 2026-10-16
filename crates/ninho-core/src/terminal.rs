//! Abre um terminal na pasta de um projeto, com as ferramentas do Ninho
//! (o PHP daquele projeto, o cliente do MySQL) na frente do PATH.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::layout::Layout;
use crate::{Error, Result};

/// O que o terminal precisa saber: onde abrir e o que pôr no PATH.
#[derive(Debug, Clone)]
pub struct Shell {
    pub cwd: PathBuf,
    /// Pastas que vão antes do PATH do sistema, na ordem.
    pub path: Vec<PathBuf>,
    /// Variáveis extras (ex.: `NPM_CONFIG_PREFIX`).
    pub env: Vec<(String, OsString)>,
    /// Linha mostrada ao abrir (ex.: `loja — PHP 8.2.34`).
    pub title: String,
}

impl Shell {
    /// PATH do sistema com as pastas do Ninho na frente.
    pub fn path_var(&self) -> Option<OsString> {
        let old = std::env::var_os("PATH").unwrap_or_default();
        let mut parts = self.path.clone();
        parts.extend(std::env::split_paths(&old));
        std::env::join_paths(parts).ok()
    }
}

/// Cmder em `bin/cmder/<versão>/` (ou direto em `bin/cmder/`), se houver.
pub fn cmder(layout: &Layout) -> Option<PathBuf> {
    let base = layout.bin().join("cmder");
    let mut candidates: Vec<PathBuf> = layout
        .installed_versions("cmder")
        .iter()
        .map(|v| base.join(v).join("Cmder.exe"))
        .collect();
    candidates.push(base.join("Cmder.exe"));
    candidates.into_iter().find(|p| p.is_file())
}

/// Abre o terminal e volta logo (não espera ele fechar).
/// Usa o Cmder se estiver instalado; senão o console padrão do sistema
/// (no Windows 11, o Windows Terminal, se for o padrão).
pub fn open(layout: &Layout, shell: &Shell) -> Result<()> {
    let mut cmd = match cmder(layout) {
        Some(exe) => {
            let mut c = Command::new(exe);
            c.arg("/START").arg(&shell.cwd);
            c
        }
        None => system_console(shell),
    };
    cmd.current_dir(&shell.cwd);
    if let Some(path) = shell.path_var() {
        cmd.env("PATH", path);
    }
    cmd.envs(shell.env.iter().map(|(k, v)| (k, v)));
    cmd.spawn()
        .map(drop)
        .map_err(|e| Error::Other(format!("Não consegui abrir o terminal: {e}")))
}

#[cfg(windows)]
fn system_console(shell: &Shell) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    let mut c = Command::new("cmd.exe");
    // `title` e `echo` sem aspas: o cmd trata o resto da linha como texto.
    let title = shell.title.replace(['&', '|', '<', '>', '^', '"'], " ");
    c.raw_arg(format!("/K title Ninho: {title} & echo Ninho: {title}"))
        .creation_flags(CREATE_NEW_CONSOLE);
    c
}

#[cfg(not(windows))]
fn system_console(_shell: &Shell) -> Command {
    // Sem um terminal "padrão" portátil: tenta o do ambiente.
    let term = std::env::var("TERMINAL").unwrap_or_else(|_| "x-terminal-emulator".into());
    Command::new(term)
}

/// Pasta `bin/` de uma ferramenta, se existir (o MySQL guarda o cliente lá).
pub(crate) fn bin_dir(dir: &Path) -> Option<PathBuf> {
    [dir.join("bin"), dir.to_path_buf()]
        .into_iter()
        .find(|d| d.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acha_o_cmder() {
        let dir = tempfile::tempdir().unwrap();
        let l = Layout::new(dir.path());
        assert_eq!(cmder(&l), None);

        let v = l.tool_dir("cmder", "1.3.25");
        std::fs::create_dir_all(&v).unwrap();
        std::fs::write(v.join("Cmder.exe"), "").unwrap();
        assert_eq!(cmder(&l), Some(v.join("Cmder.exe")));
    }

    #[test]
    fn ninho_vem_antes_no_path() {
        let shell = Shell {
            cwd: PathBuf::from("."),
            path: vec![PathBuf::from("ninho-php")],
            env: vec![],
            title: String::new(),
        };
        let path = shell.path_var().unwrap();
        let first = std::env::split_paths(&path).next().unwrap();
        assert_eq!(first, PathBuf::from("ninho-php"));
    }
}
