//! Arquivo hosts do sistema. O Ninho só mexe no bloco entre os marcadores
//! abaixo; o resto do arquivo fica intacto.

use std::path::PathBuf;

use crate::{Error, Result};

const BEGIN: &str = "# >>> ninho (gerado automaticamente; não edite) >>>";
const END: &str = "# <<< ninho <<<";

pub fn hosts_path() -> PathBuf {
    if cfg!(windows) {
        let sysroot = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        PathBuf::from(sysroot).join(r"System32\drivers\etc\hosts")
    } else {
        PathBuf::from("/etc/hosts")
    }
}

/// Devolve o arquivo com o bloco do Ninho trocado pelas entradas atuais.
pub fn render(existing: &str, domains: &[String]) -> String {
    let newline = if existing.contains("\r\n") { "\r\n" } else { "\n" };

    let mut kept: Vec<&str> = Vec::new();
    let mut inside = false;
    for line in existing.lines() {
        match line.trim() {
            BEGIN => inside = true,
            END => inside = false,
            _ if !inside => kept.push(line),
            _ => {}
        }
    }
    while kept.last().is_some_and(|l| l.trim().is_empty()) {
        kept.pop();
    }

    let mut out = kept.join(newline);
    if !domains.is_empty() {
        if !out.is_empty() {
            out.push_str(newline);
            out.push_str(newline);
        }
        out.push_str(BEGIN);
        for d in domains {
            out.push_str(&format!("{newline}127.0.0.1 {d}{newline}::1 {d}"));
        }
        out.push_str(newline);
        out.push_str(END);
    }
    out.push_str(newline);
    out
}

/// Atualiza o arquivo hosts. Devolve `Ok(false)` se já estava em dia.
/// No Windows, escrever exige rodar como administrador.
pub fn sync(domains: &[String]) -> Result<bool> {
    let path = hosts_path();
    let current = std::fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
    let next = render(&current, domains);
    if next == current {
        return Ok(false);
    }
    std::fs::write(&path, next).map_err(|e| {
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            Error::Other(format!(
                "Sem permissão para editar {}. Rode o Ninho como administrador \
                 ou desligue manage_hosts no ninho.toml.",
                path.display()
            ))
        } else {
            Error::io(&path, e)
        }
    })?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insere_e_e_idempotente() {
        let base = "127.0.0.1 localhost\n";
        let d = vec!["loja.test".to_string()];
        let um = render(base, &d);
        assert!(um.starts_with("127.0.0.1 localhost\n\n# >>> ninho"));
        assert!(um.contains("127.0.0.1 loja.test\n::1 loja.test\n"));
        assert_eq!(render(&um, &d), um);
    }

    #[test]
    fn troca_e_remove_o_bloco() {
        let base = "127.0.0.1 localhost\n";
        let com = render(base, &["a.test".into(), "b.test".into()]);
        let so_b = render(&com, &["b.test".into()]);
        assert!(!so_b.contains("a.test"));
        assert!(so_b.contains("b.test"));
        assert_eq!(render(&so_b, &[]), base);
    }

    #[test]
    fn preserva_crlf_e_linhas_do_usuario() {
        let base = "# meu comentário\r\n10.0.0.5 servidor\r\n";
        let out = render(base, &["x.test".into()]);
        assert!(out.contains("10.0.0.5 servidor\r\n\r\n# >>> ninho"));
        assert!(!out.replace("\r\n", "").contains('\n'));
    }
}
