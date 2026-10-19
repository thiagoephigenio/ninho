//! Clonar projetos com o Git do sistema. O Ninho não traz o Git: usa o
//! que estiver instalado e avisa quando não houver nenhum.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::project::valid_new_name;
use crate::{Error, Result};

pub const DOWNLOAD_URL: &str = "https://git-scm.com/downloads";

/// O `git` do PATH ou, no Windows, o de uma instalação padrão. A segunda
/// opção cobre quem instala o Git com o Ninho aberto: o PATH deste
/// processo não muda até ele ser reaberto.
pub fn find() -> Option<PathBuf> {
    let mut candidates = vec![PathBuf::from("git")];
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramW6432", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(var) {
                let base = PathBuf::from(base);
                candidates.push(base.join(r"Git\cmd\git.exe"));
                candidates.push(base.join(r"Programs\Git\cmd\git.exe"));
            }
        }
    }
    candidates.into_iter().find(|git| version_of(git).is_some())
}

/// `git version 2.47.1.windows.1` → `2.47.1.windows.1`.
pub fn version() -> Option<String> {
    version_of(&find()?)
}

fn version_of(git: &Path) -> Option<String> {
    let out = command(git).arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Some(text.trim().trim_start_matches("git version").trim().to_string())
}

/// Só endereços de rede (`https://`, `ssh://`, `git@host:`). Fica de fora
/// o que o git trataria como opção ou caminho local.
pub fn valid_url(url: &str) -> bool {
    let url = url.trim();
    let scheme = ["https://", "http://", "ssh://", "git://"]
        .iter()
        .any(|s| url.starts_with(s));
    let scp = url.starts_with("git@") && url.contains(':');
    (scheme || scp) && !url.chars().any(char::is_whitespace)
}

/// `git clone <url> www/<name>`. Pode demorar: chame fora de qualquer trava.
pub fn clone(www: &Path, url: &str, name: &str) -> Result<PathBuf> {
    let url = url.trim();
    if !valid_url(url) {
        return Err(Error::Other(
            "Endereço inválido. Use algo como https://github.com/usuario/projeto.git".into(),
        ));
    }
    if !valid_new_name(name) {
        return Err(Error::Other(
            "Use só letras, números, '-' e '_' no nome do projeto.".into(),
        ));
    }
    let path = www.join(name);
    if path.exists() {
        return Err(Error::Other(format!("Já existe um projeto chamado {name}.")));
    }
    let git = find().ok_or_else(|| {
        Error::Other(format!(
            "O Git não está instalado. Baixe em {DOWNLOAD_URL} e tente de novo."
        ))
    })?;
    let out = command(&git)
        .args(["clone", "--", url, name])
        .current_dir(www)
        // Sem console para digitar senha: falha em vez de travar. O login
        // do Git Credential Manager (janela própria) continua funcionando.
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|e| Error::Other(format!("Não consegui rodar o Git: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let tail: Vec<&str> = err.lines().rev().take(3).collect();
        return Err(Error::Other(format!(
            "O git clone falhou: {}",
            tail.into_iter().rev().collect::<Vec<_>>().join(" ")
        )));
    }
    Ok(path)
}

fn command(git: &Path) -> Command {
    let mut cmd = Command::new(git);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enderecos_aceitos() {
        assert!(valid_url("https://github.com/laravel/laravel.git"));
        assert!(valid_url("git@github.com:empresa/loja.git"));
        assert!(valid_url("ssh://git@gitlab.com/x/y.git"));
        assert!(!valid_url("--upload-pack=calc"));
        assert!(!valid_url("C:\\outro\\repo"));
        assert!(!valid_url("ext::sh -c calc"));
        assert!(!valid_url("https://github.com/a b"));
        assert!(!valid_url(""));
    }

    #[test]
    fn recusa_antes_de_chamar_o_git() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("loja")).unwrap();
        let url = "https://github.com/x/loja.git";
        assert!(clone(dir.path(), "nada", "loja").is_err());
        assert!(clone(dir.path(), url, "../fora").is_err());
        let erro = clone(dir.path(), url, "loja").unwrap_err().to_string();
        assert!(erro.contains("Já existe"), "{erro}");
    }
}
