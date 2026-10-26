//! Terminais dentro da janela: cada aba da interface é um PowerShell num
//! pseudoconsole (ConPTY no Windows). A saída vai para o xterm.js por um
//! `Channel`; a entrada e o tamanho chegam pelos comandos `term_*`.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use ninho_core::terminal::Shell;
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use tauri::ipc::Channel;

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum TermEvent {
    Data { data: String },
    Exit { code: u32 },
}

struct Session {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    /// Pasta onde o shell abriu; é dela que sai a branch mostrada.
    cwd: PathBuf,
}

#[derive(Default, Clone)]
pub struct Terminals {
    next: Arc<AtomicU32>,
    sessions: Arc<Mutex<HashMap<u32, Session>>>,
}

fn err(e: impl std::fmt::Display) -> String {
    format!("Não consegui abrir o terminal: {e}")
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.max(1),
        cols: cols.max(1),
        pixel_width: 0,
        pixel_height: 0,
    }
}

impl Terminals {
    /// Sobe o shell e devolve o id da sessão. Quando ele sai, a sessão
    /// some sozinha e a interface recebe `Exit`.
    pub fn spawn(
        &self,
        shell: &Shell,
        cols: u16,
        rows: u16,
        events: Channel<TermEvent>,
    ) -> Result<u32, String> {
        let pair = native_pty_system()
            .openpty(size(cols, rows))
            .map_err(err)?;

        let mut cmd = default_shell();
        cmd.cwd(&shell.cwd);
        if let Some(path) = shell.path_var() {
            cmd.env("PATH", path);
        }
        for (k, v) in &shell.env {
            cmd.env(k, v);
        }
        let mut child = pair.slave.spawn_command(cmd).map_err(err)?;
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader().map_err(err)?;
        let writer = pair.master.take_writer().map_err(err)?;
        let killer = child.clone_killer();

        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        self.sessions.lock().unwrap().insert(
            id,
            Session {
                master: pair.master,
                writer,
                killer,
                cwd: shell.cwd.clone(),
            },
        );

        let out = events.clone();
        let reading = std::thread::spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            // Pedaço de um caractere UTF-8 que ficou entre duas leituras.
            let mut pending = Vec::new();
            loop {
                let n = match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                pending.extend_from_slice(&buf[..n]);
                let data = take_utf8(&mut pending);
                if !data.is_empty() && out.send(TermEvent::Data { data }).is_err() {
                    break;
                }
            }
        });

        // No Windows a leitura só termina quando o pseudoconsole fecha:
        // por isso quem espera o processo é que larga a sessão.
        let sessions = self.sessions.clone();
        std::thread::spawn(move || {
            let code = child.wait().map(|s| s.exit_code()).unwrap_or(1);
            sessions.lock().unwrap().remove(&id);
            let _ = reading.join();
            let _ = events.send(TermEvent::Exit { code });
        });

        Ok(id)
    }

    pub fn write(&self, id: u32, data: &str) -> Result<(), String> {
        let mut sessions = self.sessions.lock().unwrap();
        let s = sessions.get_mut(&id).ok_or("Terminal já fechado.")?;
        s.writer
            .write_all(data.as_bytes())
            .and_then(|_| s.writer.flush())
            .map_err(|e| e.to_string())
    }

    pub fn resize(&self, id: u32, cols: u16, rows: u16) -> Result<(), String> {
        let sessions = self.sessions.lock().unwrap();
        match sessions.get(&id) {
            Some(s) => s.master.resize(size(cols, rows)).map_err(|e| e.to_string()),
            None => Ok(()),
        }
    }

    /// Branch do Git na pasta do terminal; `None` fora de um repositório.
    pub fn branch(&self, id: u32) -> Option<String> {
        ninho_core::git::branch(&self.cwd(id)?)
    }

    /// Pasta onde o shell da sessão abriu.
    pub fn cwd(&self, id: u32) -> Option<PathBuf> {
        Some(self.sessions.lock().unwrap().get(&id)?.cwd.clone())
    }

    pub fn kill(&self, id: u32) {
        if let Some(mut s) = self.sessions.lock().unwrap().remove(&id) {
            let _ = s.killer.kill();
        }
    }

    pub fn kill_all(&self) {
        let all: Vec<_> = self.sessions.lock().unwrap().drain().collect();
        for (_, mut s) in all {
            let _ = s.killer.kill();
        }
    }
}

/// Tira de `pending` o maior prefixo em UTF-8 válido. Um caractere
/// cortado no fim fica para a próxima leitura; bytes inválidos viram `�`.
fn take_utf8(pending: &mut Vec<u8>) -> String {
    let keep = match std::str::from_utf8(pending) {
        Ok(_) => 0,
        Err(e) if e.error_len().is_none() => pending.len() - e.valid_up_to(),
        Err(_) => 0,
    };
    let rest = pending.split_off(pending.len() - keep);
    let data = String::from_utf8_lossy(pending).into_owned();
    *pending = rest;
    data
}

/// PowerShell 7 (`pwsh`) se estiver instalado; senão o Windows PowerShell.
#[cfg(windows)]
fn default_shell() -> CommandBuilder {
    let exe = find_in_path("pwsh.exe").unwrap_or_else(|| PathBuf::from("powershell.exe"));
    let mut cmd = CommandBuilder::new(exe);
    cmd.arg("-NoLogo");
    cmd
}

#[cfg(not(windows))]
fn default_shell() -> CommandBuilder {
    let exe = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
    let mut cmd = CommandBuilder::new(exe);
    cmd.env("TERM", "xterm-256color");
    cmd
}

#[cfg(windows)]
fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_cortado_espera_o_resto() {
        let bytes = "ação".as_bytes();
        let mut pending = bytes[..2].to_vec(); // "a" + metade do "ç"
        assert_eq!(take_utf8(&mut pending), "a");
        pending.extend_from_slice(&bytes[2..]);
        assert_eq!(take_utf8(&mut pending), "ção");
        assert!(pending.is_empty());
    }
}
