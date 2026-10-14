use std::cmp::Ordering;
use std::path::PathBuf;

use crate::{Error, Result};

/// Estrutura de pastas do Ninho:
///
/// ```text
/// <raiz>/
///   ninho.toml
///   bin/<ferramenta>/<versão>/   binários baixados (nginx, apache, php, mysql, mailpit)
///   www/<projeto>/               seus projetos
///   etc/                         configurações geradas (não edite à mão)
///   data/                        dados (MySQL, temporários do nginx)
///   logs/
/// ```
#[derive(Debug, Clone)]
pub struct Layout {
    pub root: PathBuf,
}

impl Layout {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// `NINHO_ROOT`, ou `C:\ninho` no Windows, ou `~/ninho` nos demais.
    pub fn default_root() -> PathBuf {
        if let Some(p) = std::env::var_os("NINHO_ROOT") {
            return PathBuf::from(p);
        }
        if cfg!(windows) {
            PathBuf::from(r"C:\ninho")
        } else {
            dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")).join("ninho")
        }
    }

    pub fn config_file(&self) -> PathBuf {
        self.root.join("ninho.toml")
    }
    pub fn bin(&self) -> PathBuf {
        self.root.join("bin")
    }
    pub fn www(&self) -> PathBuf {
        self.root.join("www")
    }
    pub fn etc(&self) -> PathBuf {
        self.root.join("etc")
    }
    pub fn data(&self) -> PathBuf {
        self.root.join("data")
    }
    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }

    pub fn ensure(&self) -> Result<()> {
        for dir in [
            self.bin(),
            self.www(),
            self.etc().join("nginx/sites"),
            self.etc().join("apache/sites"),
            self.data().join("nginx/temp"),
            self.data().join("nginx/logs"),
            self.data().join("mysql"),
            self.logs(),
        ] {
            std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
        }
        Ok(())
    }

    pub fn tool_dir(&self, tool: &str, version: &str) -> PathBuf {
        self.bin().join(tool).join(version)
    }

    /// Versões instaladas de uma ferramenta, da mais nova para a mais velha.
    pub fn installed_versions(&self, tool: &str) -> Vec<String> {
        let mut out: Vec<String> = std::fs::read_dir(self.bin().join(tool))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| !n.starts_with('.'))
            .collect();
        out.sort_by(|a, b| compare_versions(b, a));
        out
    }

    /// A versão pedida, se instalada; senão a mais nova instalada.
    pub fn pick_version(&self, tool: &str, wanted: Option<&str>) -> Option<String> {
        let installed = self.installed_versions(tool);
        match wanted {
            Some(w) => installed.iter().find(|v| version_matches(v, w)).cloned(),
            None => installed.into_iter().next(),
        }
    }
}

/// `8.3` casa com `8.3.14`; `8.3.14` casa só com ele mesmo.
pub fn version_matches(installed: &str, wanted: &str) -> bool {
    installed == wanted || installed.starts_with(&format!("{wanted}."))
}

/// Compara versões pelos números (`8.10` > `8.9`), com o texto como desempate.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let nums = |s: &str| -> Vec<u64> {
        s.split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse().ok())
            .collect()
    };
    nums(a).cmp(&nums(b)).then_with(|| a.cmp(b))
}

/// Nome do executável na plataforma atual (`nginx` → `nginx.exe` no Windows).
pub fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

pub(crate) fn first_existing(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|p| p.is_file()).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordena_versoes_numericamente() {
        let mut v = vec!["8.2.1", "8.10.0", "8.9.30", "7.4.33"];
        v.sort_by(|a, b| compare_versions(b, a));
        assert_eq!(v, ["8.10.0", "8.9.30", "8.2.1", "7.4.33"]);
    }

    #[test]
    fn prefixo_de_versao() {
        assert!(version_matches("8.3.14", "8.3"));
        assert!(!version_matches("8.30.0", "8.3"));
        assert!(version_matches("8.3.14", "8.3.14"));
    }

    #[test]
    fn escolhe_versao_instalada() {
        let dir = tempfile::tempdir().unwrap();
        let l = Layout::new(dir.path());
        for v in ["8.2.27", "8.3.14", "7.4.33"] {
            std::fs::create_dir_all(l.tool_dir("php", v)).unwrap();
        }
        assert_eq!(l.pick_version("php", None).as_deref(), Some("8.3.14"));
        assert_eq!(l.pick_version("php", Some("8.2")).as_deref(), Some("8.2.27"));
        assert_eq!(l.pick_version("php", Some("8.1")), None);
    }
}
