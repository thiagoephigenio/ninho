use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Um projeto é qualquer pasta dentro de `www/`.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Project {
    pub name: String,
    pub domain: String,
    pub path: PathBuf,
    /// Pasta servida pelo servidor web (`public/` em Laravel e afins).
    pub docroot: PathBuf,
    pub kind: ProjectKind,
    /// Versão de PHP pedida pelo projeto (`.ninho.toml`), se houver.
    pub php_wanted: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ProjectKind {
    Laravel,
    Symfony,
    WordPress,
    Php,
    Static,
}

/// `.ninho.toml` opcional dentro do projeto. Este arquivo é o que permite
/// uma versão de PHP diferente por projeto.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct ProjectOverrides {
    pub php: Option<String>,
    pub docroot: Option<String>,
    pub domain: Option<String>,
}

pub fn discover(www: &Path, tld: &str) -> Vec<Project> {
    let mut out: Vec<Project> = std::fs::read_dir(www)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            if name.starts_with('.') {
                return None;
            }
            Some(load(&e.path(), &name, tld))
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn load(path: &Path, name: &str, tld: &str) -> Project {
    let ov: ProjectOverrides = std::fs::read_to_string(path.join(".ninho.toml"))
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default();

    let docroot = match &ov.docroot {
        Some(d) => path.join(d),
        None => detect_docroot(path),
    };
    let domain = ov
        .domain
        .clone()
        .unwrap_or_else(|| format!("{}.{}", slug(name), tld));

    Project {
        name: name.to_string(),
        domain,
        path: path.to_path_buf(),
        docroot,
        kind: detect_kind(path),
        php_wanted: ov.php,
    }
}

fn detect_docroot(path: &Path) -> PathBuf {
    let public = path.join("public");
    if public.is_dir() {
        public
    } else {
        path.to_path_buf()
    }
}

fn detect_kind(path: &Path) -> ProjectKind {
    let has = |f: &str| path.join(f).exists();
    if has("artisan") {
        ProjectKind::Laravel
    } else if has("symfony.lock") || has("bin/console") {
        ProjectKind::Symfony
    } else if has("wp-config.php") || has("wp-load.php") {
        ProjectKind::WordPress
    } else if has("composer.json") || has("index.php") || has("public/index.php") {
        ProjectKind::Php
    } else {
        ProjectKind::Static
    }
}

/// Nome de pasta → rótulo de domínio válido: `Meu App_2` → `meu-app-2`.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(|c| c.to_lowercase()) {
        let c = unaccent(c);
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "projeto".into()
    } else {
        trimmed
    }
}

fn unaccent(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        _ => c,
    }
}

/// Nome aceitável para um projeto novo (vira pasta e domínio).
pub fn valid_new_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && !name.starts_with('-')
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Template {
    Blank,
    Laravel,
}

/// Cria um projeto novo em `www/<name>`. Para Laravel usa o Composer do
/// PATH, rodando com o PHP padrão do Ninho na frente do PATH.
/// Pode demorar (download): chame fora de qualquer trava.
pub fn scaffold(
    www: &Path,
    name: &str,
    template: Template,
    php_dir: Option<&Path>,
) -> crate::Result<PathBuf> {
    use crate::Error;
    if !valid_new_name(name) {
        return Err(Error::Other(
            "Use só letras, números, '-' e '_' no nome do projeto.".into(),
        ));
    }
    let path = www.join(name);
    if path.exists() {
        return Err(Error::Other(format!("Já existe um projeto chamado {name}.")));
    }
    match template {
        Template::Blank => {
            let public = path.join("public");
            std::fs::create_dir_all(&public).map_err(|e| Error::io(&public, e))?;
            let index = public.join("index.php");
            let body = format!(
                "<?php // Projeto criado pelo Ninho ?>\n<!doctype html>\n<meta charset=\"utf-8\">\n\
                 <title>{name}</title>\n<h1>{name}</h1>\n<p>Funcionando com PHP <?= PHP_VERSION ?>.</p>\n"
            );
            std::fs::write(&index, body).map_err(|e| Error::io(&index, e))?;
        }
        Template::Laravel => {
            let mut cmd = std::process::Command::new(if cfg!(windows) {
                "composer.bat"
            } else {
                "composer"
            });
            cmd.args(["create-project", "laravel/laravel", name, "--no-interaction"])
                .current_dir(www);
            if let Some(dir) = php_dir {
                let old = std::env::var_os("PATH").unwrap_or_default();
                let mut parts = vec![dir.to_path_buf()];
                parts.extend(std::env::split_paths(&old));
                if let Ok(joined) = std::env::join_paths(parts) {
                    cmd.env("PATH", joined);
                }
            }
            let out = cmd.output().map_err(|e| {
                Error::Other(format!(
                    "Não consegui rodar o Composer ({e}). Instale o Composer e deixe-o no PATH."
                ))
            })?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr);
                let tail: Vec<&str> = err.lines().rev().take(5).collect();
                return Err(Error::Other(format!(
                    "O Composer falhou: {}",
                    tail.into_iter().rev().collect::<Vec<_>>().join(" ")
                )));
            }
        }
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn slug_de_nomes() {
        assert_eq!(slug("Meu App_2"), "meu-app-2");
        assert_eq!(slug("--loja--"), "loja");
        assert_eq!(slug("Promoção"), "promocao");
        assert_eq!(slug("🙂"), "projeto");
    }

    #[test]
    fn descobre_projetos_e_detecta_tipo() {
        let dir = tempfile::tempdir().unwrap();
        let www = dir.path();
        fs::create_dir_all(www.join("loja/public")).unwrap();
        fs::write(www.join("loja/artisan"), "").unwrap();
        fs::create_dir_all(www.join("blog")).unwrap();
        fs::write(www.join("blog/wp-config.php"), "").unwrap();
        fs::create_dir_all(www.join("site")).unwrap();
        fs::create_dir_all(www.join(".oculto")).unwrap();

        let ps = discover(www, "test");
        let nomes: Vec<_> = ps.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(nomes, ["blog", "loja", "site"]);

        let loja = &ps[1];
        assert_eq!(loja.kind, ProjectKind::Laravel);
        assert_eq!(loja.domain, "loja.test");
        assert!(loja.docroot.ends_with("public"));

        assert_eq!(ps[0].kind, ProjectKind::WordPress);
        assert_eq!(ps[2].kind, ProjectKind::Static);
    }

    #[test]
    fn overrides_do_projeto() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("legado");
        fs::create_dir_all(p.join("htdocs")).unwrap();
        fs::write(
            p.join(".ninho.toml"),
            "php = \"7.4\"\ndocroot = \"htdocs\"\ndomain = \"antigo.test\"\n",
        )
        .unwrap();
        let ps = discover(dir.path(), "test");
        assert_eq!(ps[0].php_wanted.as_deref(), Some("7.4"));
        assert!(ps[0].docroot.ends_with("htdocs"));
        assert_eq!(ps[0].domain, "antigo.test");
    }

    #[test]
    fn nomes_validos() {
        assert!(valid_new_name("minha-loja_2"));
        assert!(!valid_new_name("../fora"));
        assert!(!valid_new_name(""));
        assert!(!valid_new_name("com espaço"));
    }
}
