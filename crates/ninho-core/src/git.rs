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

/// Branch atual do repositório que contém `dir`, lendo o `.git/HEAD`
/// direto (sem subir o git). Fora de branch devolve o commit abreviado;
/// fora de um repositório, `None`.
pub fn branch(dir: &Path) -> Option<String> {
    let git_dir = dir.ancestors().find_map(|d| {
        let dot = d.join(".git");
        if dot.is_dir() {
            return Some(dot);
        }
        // Worktree ou submódulo: `.git` é um arquivo `gitdir: <caminho>`.
        let text = std::fs::read_to_string(&dot).ok()?;
        let target = text.trim().strip_prefix("gitdir:")?.trim();
        Some(d.join(target))
    })?;
    let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();
    match head.strip_prefix("ref:") {
        Some(r) => Some(r.trim().trim_start_matches("refs/heads/").to_string()),
        None => Some(head.get(..7)?.to_string()),
    }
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
    fn branch_do_head() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("app/src");
        std::fs::create_dir_all(&sub).unwrap();
        let git = dir.path().join(".git");
        std::fs::create_dir(&git).unwrap();

        std::fs::write(git.join("HEAD"), "ref: refs/heads/feature/login\n").unwrap();
        assert_eq!(branch(&sub).as_deref(), Some("feature/login"));

        std::fs::write(git.join("HEAD"), "90fc198abcdef0123456789\n").unwrap();
        assert_eq!(branch(&sub).as_deref(), Some("90fc198"));
    }

    #[test]
    fn worktree_aponta_para_outro_gitdir() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("repo.git");
        std::fs::create_dir(&real).unwrap();
        std::fs::write(real.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        let wt = dir.path().join("wt");
        std::fs::create_dir(&wt).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", real.display())).unwrap();
        assert_eq!(branch(&wt).as_deref(), Some("main"));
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
