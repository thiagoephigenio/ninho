use serde::Serialize;
use std::collections::BTreeMap;

use crate::layout::version_matches;
use crate::project::Project;

/// Os php-cgi de uma versão: `workers` processos em portas seguidas a
/// partir de `port`. O servidor web distribui as requisições entre eles.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PhpPool {
    pub version: String,
    /// Porta do primeiro processo; identifica o pool.
    pub port: u16,
    pub workers: u16,
}

impl PhpPool {
    pub fn ports(&self) -> impl Iterator<Item = u16> + '_ {
        (0..self.workers).map(|i| self.port + i)
    }
}

/// Qual versão de PHP cada projeto usa e quais php-cgi precisam subir.
#[derive(Debug, Clone, Default, Serialize)]
pub struct PhpPlan {
    pub default: Option<String>,
    pub pools: Vec<PhpPool>,
    /// nome do projeto → versão
    pub by_project: BTreeMap<String, String>,
    pub warnings: Vec<String>,
}

impl PhpPlan {
    pub fn pool_for(&self, project: &str) -> Option<&PhpPool> {
        let v = self.by_project.get(project)?;
        self.pools.iter().find(|p| &p.version == v)
    }
}

/// `installed` vem da mais nova para a mais velha (como `Layout::installed_versions`).
pub fn plan(
    installed: &[String],
    default_wanted: Option<&str>,
    projects: &[Project],
    base_port: u16,
    workers: u16,
) -> PhpPlan {
    let workers = workers.max(1);
    let mut out = PhpPlan::default();
    let find = |w: &str| installed.iter().find(|v| version_matches(v, w)).cloned();

    out.default = match default_wanted {
        Some(w) => find(w).or_else(|| {
            out.warnings.push(format!(
                "PHP padrão {w} não está instalado; usando a versão mais nova."
            ));
            installed.first().cloned()
        }),
        None => installed.first().cloned(),
    };

    let Some(default) = out.default.clone() else {
        if !projects.is_empty() {
            out.warnings
                .push("Nenhuma versão de PHP instalada em bin/php/.".into());
        }
        return out;
    };

    for p in projects {
        let version = match &p.php_wanted {
            Some(w) => find(w).unwrap_or_else(|| {
                out.warnings.push(format!(
                    "{} pede PHP {w}, que não está instalado; usando {default}.",
                    p.name
                ));
                default.clone()
            }),
            None => default.clone(),
        };
        out.by_project.insert(p.name.clone(), version);
    }

    // Um bloco estável de portas por versão instalada; só sobem as versões em uso.
    for (i, v) in installed.iter().enumerate() {
        let used = *v == default || out.by_project.values().any(|u| u == v);
        if used {
            out.pools.push(PhpPool {
                version: v.clone(),
                port: base_port + i as u16 * workers,
                workers,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::ProjectKind;
    use std::path::PathBuf;

    fn proj(name: &str, php: Option<&str>) -> Project {
        Project {
            name: name.into(),
            domain: format!("{name}.test"),
            path: PathBuf::from(name),
            docroot: PathBuf::from(name),
            kind: ProjectKind::Php,
            php_wanted: php.map(Into::into),
            node_wanted: None,
            port: None,
        }
    }

    #[test]
    fn php_por_projeto() {
        let installed: Vec<String> = ["8.3.14", "8.2.27", "7.4.33"].map(String::from).into();
        let projects = [proj("novo", None), proj("legado", Some("7.4")), proj("x", Some("5.6"))];
        let plan = plan(&installed, None, &projects, 9100, 4);

        assert_eq!(plan.default.as_deref(), Some("8.3.14"));
        assert_eq!(plan.by_project["legado"], "7.4.33");
        assert_eq!(plan.by_project["x"], "8.3.14");
        assert_eq!(plan.warnings.len(), 1);
        // 8.2 não é usada, então não sobe, mas a faixa dela (9104-9107) fica reservada.
        assert_eq!(
            plan.pools,
            vec![
                PhpPool { version: "8.3.14".into(), port: 9100, workers: 4 },
                PhpPool { version: "7.4.33".into(), port: 9108, workers: 4 },
            ]
        );
        let legado = plan.pool_for("legado").unwrap();
        assert_eq!(legado.ports().collect::<Vec<_>>(), [9108, 9109, 9110, 9111]);
    }

    #[test]
    fn workers_zero_vira_um() {
        let installed: Vec<String> = ["8.3.14", "7.4.33"].map(String::from).into();
        let plan = plan(&installed, None, &[proj("a", Some("7.4"))], 9100, 0);
        assert_eq!(plan.pool_for("a").unwrap().ports().collect::<Vec<_>>(), [9101]);
    }

    #[test]
    fn sem_php_instalado() {
        let plan = plan(&[], None, &[proj("a", None)], 9100, 4);
        assert!(plan.pools.is_empty());
        assert_eq!(plan.warnings.len(), 1);
    }
}
