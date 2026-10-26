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

/// Branches para o seletor: as locais e, à parte, as remotas que ainda
/// não têm cópia local (o `git switch` cria a local ao escolher uma).
#[derive(Debug, Default, Clone, PartialEq, serde::Serialize)]
pub struct Branches {
    pub local: Vec<String>,
    pub remote: Vec<String>,
}

pub fn branches(dir: &Path) -> Result<Branches> {
    let out = run(dir, &["for-each-ref", "--format=%(refname)", "refs/heads", "refs/remotes"])?;
    Ok(parse_branches(&out))
}

fn parse_branches(refs: &str) -> Branches {
    let mut b = Branches::default();
    let mut remote = Vec::new();
    for r in refs.lines().map(str::trim) {
        if let Some(name) = r.strip_prefix("refs/heads/") {
            b.local.push(name.to_string());
        } else if let Some((_, name)) = r.strip_prefix("refs/remotes/").and_then(|r| r.split_once('/')) {
            if name != "HEAD" {
                remote.push(name.to_string());
            }
        }
    }
    remote.retain(|n| !b.local.contains(n));
    remote.sort();
    remote.dedup();
    b.remote = remote;
    b
}

/// `git switch <branch>`. Quando o Git recusa, o erro já vem explicado
/// em português (mudanças não salvas, conflitos…).
pub fn checkout(dir: &Path, branch: &str) -> Result<()> {
    if branch.is_empty() || branch.starts_with('-') || branch.chars().any(char::is_whitespace) {
        return Err(Error::Other(format!("Nome de branch inválido: {branch}")));
    }
    run(dir, &["switch", branch]).map(|_| ())
}

/// Roda o git em `dir` e devolve a saída; na falha, o erro amigável.
fn run(dir: &Path, args: &[&str]) -> Result<String> {
    let git = find().ok_or_else(|| {
        Error::Other(format!("O Git não está instalado. Baixe em {DOWNLOAD_URL}."))
    })?;
    let out = command(&git)
        .args(args)
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        // Mensagens em inglês para dar para reconhecê-las abaixo.
        .env("LC_ALL", "C")
        .env("LANGUAGE", "C")
        .output()
        .map_err(|e| Error::Other(format!("Não consegui rodar o Git: {e}")))?;
    if !out.status.success() {
        return Err(Error::Other(friendly(&String::from_utf8_lossy(&out.stderr))));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Traduz as recusas mais comuns do git em algo que diga o que fazer.
fn friendly(stderr: &str) -> String {
    // A lista de arquivos vem indentada logo depois do aviso.
    let files_after = |marker: &str| -> Vec<String> {
        stderr
            .lines()
            .skip_while(|l| !l.contains(marker))
            .skip(1)
            .take_while(|l| l.starts_with('\t') || l.starts_with("  "))
            .map(|l| l.trim().to_string())
            .collect()
    };
    let list = |files: Vec<String>| -> String {
        let more = files.len().saturating_sub(5);
        let mut s = files.into_iter().take(5).collect::<Vec<_>>().join(", ");
        if more > 0 {
            s.push_str(&format!(" e mais {more}"));
        }
        s
    };

    if stderr.contains("Your local changes to the following files would be overwritten") {
        let files = files_after("would be overwritten");
        return format!(
            "Você tem mudanças não salvas que seriam perdidas: {}. Faça commit ou guarde com `git stash` antes de trocar.",
            list(files)
        );
    }
    if stderr.contains("untracked working tree files would be overwritten") {
        let files = files_after("would be overwritten");
        return format!(
            "Arquivos novos (fora do Git) seriam sobrescritos: {}. Mova, apague ou adicione esses arquivos antes de trocar.",
            list(files)
        );
    }
    if stderr.contains("resolve your current index first") || stderr.contains("unmerged") {
        return "Há conflitos de merge não resolvidos. Resolva (ou cancele com `git merge --abort`) antes de trocar.".into();
    }
    if stderr.contains("is already checked out at") || stderr.contains("is already used by worktree") {
        return "Essa branch já está aberta em outra worktree.".into();
    }
    if stderr.contains("invalid reference") || stderr.contains("did not match any") {
        return "Essa branch não existe mais. Rode `git fetch` e tente de novo.".into();
    }
    if stderr.contains("not a git repository") {
        return "Esta pasta não é um repositório Git.".into();
    }
    let tail: Vec<&str> = stderr.lines().filter(|l| !l.trim().is_empty()).rev().take(3).collect();
    format!("O Git recusou: {}", tail.into_iter().rev().collect::<Vec<_>>().join(" "))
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
    fn lista_branches_sem_repetir_remotas() {
        let refs = "refs/heads/main\nrefs/heads/feature/x\nrefs/remotes/origin/HEAD\n\
                    refs/remotes/origin/main\nrefs/remotes/origin/hotfix\nrefs/remotes/upstream/hotfix\n";
        let b = parse_branches(refs);
        assert_eq!(b.local, ["main", "feature/x"]);
        assert_eq!(b.remote, ["hotfix"]);
    }

    #[test]
    fn erros_do_checkout_em_portugues() {
        let dirty = "error: Your local changes to the following files would be overwritten by checkout:\n\
                     \tapp/User.php\n\troutes/web.php\nPlease commit your changes or stash them before you switch branches.\nAborting\n";
        let msg = friendly(dirty);
        assert!(msg.contains("mudanças não salvas"), "{msg}");
        assert!(msg.contains("app/User.php, routes/web.php"), "{msg}");

        let untracked = "error: The following untracked working tree files would be overwritten by checkout:\n\tnovo.txt\nPlease move or remove them before you switch branches.\nAborting\n";
        assert!(friendly(untracked).contains("novo.txt"));
        assert!(friendly("error: you need to resolve your current index first\n").contains("conflitos"));
        assert!(friendly("fatal: weird\n").contains("fatal: weird"));
    }

    /// Com o git de verdade: troca, lista e recusa com mudança pendente.
    #[test]
    fn checkout_num_repositorio_real() {
        let Some(git) = find() else { return };
        let dir = tempfile::tempdir().unwrap();
        let sh = |args: &[&str]| {
            let ok = command(&git)
                .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "init.defaultBranch=main"])
                .args(args)
                .current_dir(dir.path())
                .output()
                .unwrap()
                .status
                .success();
            assert!(ok, "git {args:?}");
        };
        let file = dir.path().join("a.txt");
        sh(&["init", "-q"]);
        std::fs::write(&file, "1").unwrap();
        sh(&["add", "."]);
        sh(&["commit", "-qm", "1"]);
        sh(&["branch", "outra"]);
        std::fs::write(&file, "2").unwrap();
        sh(&["commit", "-qam", "2"]);

        let b = branches(dir.path()).unwrap();
        assert_eq!(b.local, ["main", "outra"]);

        std::fs::write(&file, "sujo").unwrap();
        let erro = checkout(dir.path(), "outra").unwrap_err().to_string();
        assert!(erro.contains("mudanças não salvas") && erro.contains("a.txt"), "{erro}");
        assert_eq!(branch(dir.path()).as_deref(), Some("main"));

        std::fs::write(&file, "2").unwrap();
        checkout(dir.path(), "outra").unwrap();
        assert_eq!(branch(dir.path()).as_deref(), Some("outra"));
    }

    #[test]
    fn checkout_recusa_nome_que_vira_opcao() {
        let dir = tempfile::tempdir().unwrap();
        assert!(checkout(dir.path(), "--orphan").is_err());
        assert!(checkout(dir.path(), "").is_err());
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
