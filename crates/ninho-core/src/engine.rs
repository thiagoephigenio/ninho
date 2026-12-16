//! `Engine` junta tudo: lê a configuração, descobre projetos, gera os
//! arquivos de configuração e controla os serviços.

use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::config::{Config, WebServer};
use crate::layout::{exe, first_existing, Layout};
use crate::php::{self, PhpPlan};
use crate::project::{self, Project, ProjectKind};
use crate::services::{Aux, ServiceSpec, Status, Supervisor};
use crate::terminal::{self, Shell};
use crate::{fwd, hosts, vhost, Error, Result};

pub const TOOLS: [&str; 6] = ["nginx", "apache", "php", "mysql", "mailpit", "node"];

pub struct Engine {
    pub layout: Layout,
    pub config: Config,
    sup: Supervisor,
    projects: Vec<Project>,
    php: PhpPlan,
    specs: Vec<ServiceSpec>,
    warnings: Vec<String>,
    /// Erro da última escrita do arquivo hosts (sobrevive a `refresh`).
    hosts_error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Snapshot {
    pub root: PathBuf,
    pub tld: String,
    pub web_server: WebServer,
    pub projects: Vec<ProjectView>,
    pub services: Vec<ServiceView>,
    pub installed: BTreeMap<String, Vec<String>>,
    /// Versão de PHP usada por quem não pede nenhuma.
    pub php_default: Option<String>,
    /// Node usado por quem não pede nenhum (o mais novo em `bin/node/`).
    pub node_default: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ProjectView {
    pub name: String,
    pub domain: String,
    pub url: String,
    pub path: PathBuf,
    pub kind: ProjectKind,
    /// Versão em uso (já resolvida: `8.2` vira `8.2.34`).
    pub php: Option<String>,
    /// O que o `.ninho.toml` pede; `None` segue o padrão.
    pub php_wanted: Option<String>,
    /// Node em uso; `None` se não há nenhum instalado ou o pedido não existe.
    pub node: Option<String>,
    pub node_wanted: Option<String>,
    /// Porta própria do projeto, se houver, e o endereço nela.
    pub port: Option<u16>,
    pub port_url: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ServiceView {
    pub id: String,
    pub label: String,
    pub version: String,
    pub port: Option<u16>,
    pub status: Status,
    pub log: PathBuf,
    /// Página do serviço, se houver (ex.: caixa de entrada do Mailpit).
    pub url: Option<String>,
}

impl Engine {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let layout = Layout::new(root);
        layout.ensure()?;
        let config = Config::load_or_create(&layout.config_file())?;
        let mut e = Self {
            layout,
            config,
            sup: Supervisor::new(),
            projects: vec![],
            php: PhpPlan::default(),
            specs: vec![],
            warnings: vec![],
            hosts_error: None,
        };
        e.refresh();
        Ok(e)
    }

    /// Relê `ninho.toml` e a pasta `www/` e recalcula o plano (sem gravar nada).
    pub fn refresh(&mut self) {
        let mut warnings = vec![];
        match Config::load_or_create(&self.layout.config_file()) {
            Ok(c) => self.config = c,
            Err(e) => warnings.push(format!("{e}. Mantendo a configuração anterior.")),
        }
        self.projects = project::discover(&self.layout.www(), &self.config.tld);
        self.php = php::plan(
            &self.layout.installed_versions("php"),
            self.config.php.default_version.as_deref(),
            &self.projects,
            self.config.php.fastcgi_base_port,
            self.config.php.workers(),
        );
        warnings.extend(self.php.warnings.clone());
        for p in &self.projects {
            if let Some(port) = p.port {
                if let Err(e) = self.check_port(&p.name, port) {
                    warnings.push(e.to_string());
                }
            }
        }
        self.specs = self.build_specs();
        self.warnings = warnings;
    }

    /// Gera as configurações do servidor web e atualiza o arquivo hosts.
    pub fn apply(&mut self) -> Result<()> {
        self.refresh();
        self.write_configs()?;
        if self.config.manage_hosts {
            let domains: Vec<String> = self.projects.iter().map(|p| p.domain.clone()).collect();
            self.hosts_error = hosts::sync(&domains).err().map(|e| e.to_string());
        }
        Ok(())
    }

    /// Sobe tudo. Devolve os erros de cada serviço que não subiu.
    pub fn start_all(&mut self) -> Vec<String> {
        if let Err(e) = self.apply() {
            return vec![e.to_string()];
        }
        let specs = self.specs.clone();
        self.start_specs(specs.iter())
    }

    fn start_specs<'a>(&mut self, specs: impl Iterator<Item = &'a ServiceSpec>) -> Vec<String> {
        let mut errors = vec![];
        for s in specs {
            if self.sup.status(s) == Status::Missing {
                continue;
            }
            if let Err(e) = self.sup.start(s) {
                errors.push(e.to_string());
            }
        }
        errors
    }

    pub fn stop_all(&mut self) {
        // Servidor web primeiro, PHP e banco depois.
        let web = self.web_id();
        self.sup.stop(web);
        self.sup.stop_all();
    }

    pub fn start(&mut self, id: &str) -> Result<()> {
        self.apply()?;
        let spec = self.spec(id)?;
        self.sup.start(&spec)
    }

    pub fn stop(&mut self, id: &str) {
        self.sup.stop(id);
    }

    /// Depois de criar projeto ou mudar config: regrava tudo e, se algo
    /// estiver rodando, ajusta os processos ao novo plano.
    pub fn reload(&mut self) -> Vec<String> {
        if let Err(e) = self.apply() {
            return vec![e.to_string()];
        }
        let running = self.sup.running_ids();
        if running.is_empty() {
            return vec![];
        }
        // Para serviços que saíram do plano (ex.: versão de PHP sem uso).
        for id in &running {
            if !self.specs.iter().any(|s| &s.id == id) {
                self.sup.stop(id);
            }
        }
        // Reinicia o servidor web para ler as configs novas e sobe o que falta.
        let web = self.web_id().to_string();
        self.sup.stop(&web);
        let specs = self.specs.clone();
        self.start_specs(
            specs
                .iter()
                .filter(|s| s.id == web || s.id.starts_with("php-") || running.contains(&s.id)),
        )
    }

    /// Estado atual para a interface. Relê `www/`, então pastas novas
    /// aparecem logo (o vhost delas é gerado no próximo `reload`/start).
    pub fn snapshot(&mut self) -> Snapshot {
        self.refresh();
        let port = self.config.web.http_port;
        let projects = self
            .projects
            .iter()
            .map(|p| ProjectView {
                name: p.name.clone(),
                domain: p.domain.clone(),
                url: if port == 80 {
                    format!("http://{}", p.domain)
                } else {
                    format!("http://{}:{port}", p.domain)
                },
                path: p.path.clone(),
                kind: p.kind,
                php: self.php.by_project.get(&p.name).cloned(),
                php_wanted: p.php_wanted.clone(),
                node: self.node_for(p),
                node_wanted: p.node_wanted.clone(),
                port: p.port,
                port_url: p.port.map(|port| format!("http://localhost:{port}")),
            })
            .collect();
        let specs = self.specs.clone();
        let mailpit_ui = format!("http://127.0.0.1:{}", self.config.mailpit.ui_port);
        let services = specs
            .iter()
            .map(|s| ServiceView {
                id: s.id.clone(),
                label: s.label.clone(),
                version: s.version.clone(),
                port: s.port,
                status: self.sup.status(s),
                log: s.log.clone(),
                url: (s.id == "mailpit").then(|| mailpit_ui.clone()),
            })
            .collect();
        Snapshot {
            root: self.layout.root.clone(),
            tld: self.config.tld.clone(),
            web_server: self.config.web.server,
            projects,
            services,
            installed: TOOLS
                .iter()
                .map(|t| (t.to_string(), self.layout.installed_versions(t)))
                .collect(),
            php_default: self.php.default.clone(),
            node_default: self.layout.pick_version("node", None),
            warnings: self
                .warnings
                .iter()
                .cloned()
                .chain(self.hosts_error.clone())
                .collect(),
        }
    }

    /// Fixa a versão de PHP de um projeto (`None` volta ao padrão) e
    /// recarrega. Só aceita versões instaladas.
    pub fn set_project_php(&mut self, name: &str, version: Option<&str>) -> Result<Vec<String>> {
        self.set_project_version(name, "php", "PHP", version)?;
        Ok(self.reload())
    }

    /// Fixa a versão do Node de um projeto (`None` volta ao padrão).
    /// O Node não é um serviço: só muda o terminal do projeto.
    pub fn set_project_node(&mut self, name: &str, version: Option<&str>) -> Result<()> {
        self.set_project_version(name, "node", "Node", version)
    }

    fn set_project_version(
        &mut self,
        name: &str,
        tool: &str,
        label: &str,
        version: Option<&str>,
    ) -> Result<()> {
        self.refresh();
        let path = self.project(name)?.path.clone();
        if let Some(v) = version {
            if !self.layout.installed_versions(tool).iter().any(|i| i == v) {
                return Err(Error::Other(format!("{label} {v} não está instalado.")));
            }
        }
        project::set_version(&path, tool, version)
    }

    /// Dá ao projeto uma porta só dele (`None` tira) e recarrega.
    pub fn set_project_port(&mut self, name: &str, port: Option<u16>) -> Result<Vec<String>> {
        self.refresh();
        let path = self.project(name)?.path.clone();
        if let Some(p) = port {
            self.check_port(name, p)?;
        }
        project::set_port(&path, port)?;
        Ok(self.reload())
    }

    /// A porta não pode ser de outro serviço do Ninho nem de outro projeto.
    fn check_port(&self, name: &str, port: u16) -> Result<()> {
        let c = &self.config;
        let mut taken = vec![(c.web.http_port, "do servidor web".to_string())];
        if c.mysql.enabled {
            taken.push((c.mysql.port, "do MySQL".into()));
        }
        if c.mailpit.enabled {
            taken.push((c.mailpit.smtp_port, "do SMTP do Mailpit".into()));
            taken.push((c.mailpit.ui_port, "do Mailpit".into()));
        }
        // Cada versão instalada tem `workers` portas FastCGI reservadas.
        let php_ports = self.layout.installed_versions("php").len() as u16 * c.php.workers();
        for i in 0..php_ports {
            taken.push((c.php.fastcgi_base_port + i, "do PHP".into()));
        }
        for p in &self.projects {
            if p.name != name {
                if let Some(other) = p.port {
                    taken.push((other, format!("do projeto {}", p.name)));
                }
            }
        }
        match taken.into_iter().find(|(t, _)| *t == port) {
            Some((_, who)) => Err(Error::Other(format!(
                "{name}: a porta {port} já é {who}."
            ))),
            None if port == 0 => Err(Error::Other("A porta 0 não vale.".into())),
            None => Ok(()),
        }
    }

    fn project(&self, name: &str) -> Result<&Project> {
        self.projects
            .iter()
            .find(|p| p.name == name)
            .ok_or_else(|| Error::Other(format!("Projeto {name} não encontrado.")))
    }

    /// Node do projeto: o pedido (se instalado) ou o mais novo.
    fn node_for(&self, p: &Project) -> Option<String> {
        self.layout.pick_version("node", p.node_wanted.as_deref())
    }

    /// Pasta da versão padrão do PHP (para o Composer usar o PHP do Ninho).
    pub fn default_php_dir(&self) -> Option<PathBuf> {
        self.php
            .default
            .as_ref()
            .map(|v| self.layout.tool_dir("php", v))
    }

    /// Abre um terminal na pasta do projeto, com o PHP e o Node dele e o
    /// cliente do MySQL na frente do PATH.
    pub fn open_terminal(&mut self, name: &str) -> Result<()> {
        let shell = self.shell(Some(name))?;
        terminal::open(&self.layout, &shell)
    }

    /// Ambiente de um terminal: na pasta do projeto, com o PHP e o Node
    /// dele e o cliente do MySQL na frente do PATH. Sem projeto, abre na
    /// raiz do Ninho com as versões padrão.
    pub fn shell(&mut self, name: Option<&str>) -> Result<Shell> {
        self.refresh();
        let (cwd, php, node, mut title) = match name {
            Some(name) => {
                let p = self.project(name)?;
                let node = self.node_for(p);
                if let (Some(w), None) = (&p.node_wanted, &node) {
                    return Err(Error::Other(format!(
                        "{name} pede Node {w}, que não está instalado em bin/node/."
                    )));
                }
                let php = self.php.by_project.get(name).cloned();
                (p.path.clone(), php, node, name.to_string())
            }
            None => (
                self.layout.root.clone(),
                self.php.default.clone(),
                self.layout.pick_version("node", None),
                "Ninho".to_string(),
            ),
        };
        let mut path = Vec::new();
        let mut env = Vec::new();
        if let Some(v) = &php {
            path.push(self.layout.tool_dir("php", v));
            title.push_str(&format!(" - PHP {v}"));
        }
        if let Some(v) = &node {
            let dir = self.layout.tool_dir("node", v);
            // Globais do npm (`npm i -g`) separados por versão, como no nvm.
            env.push(("NPM_CONFIG_PREFIX".to_string(), dir.clone().into_os_string()));
            path.push(dir);
            title.push_str(&format!(" - Node {v}"));
        }
        if let Some(v) = self
            .layout
            .pick_version("mysql", self.config.mysql.version.as_deref())
        {
            path.extend(terminal::bin_dir(&self.layout.tool_dir("mysql", &v)));
        }
        Ok(Shell {
            cwd,
            path,
            env,
            title,
        })
    }

    // ------------------------------------------------------------ interno

    fn web_id(&self) -> &'static str {
        match self.config.web.server {
            WebServer::Nginx => "nginx",
            WebServer::Apache => "apache",
        }
    }

    fn spec(&self, id: &str) -> Result<ServiceSpec> {
        self.specs
            .iter()
            .find(|s| s.id == id)
            .cloned()
            .ok_or_else(|| Error::Other(format!("serviço desconhecido: {id}")))
    }

    fn write_configs(&self) -> Result<()> {
        let l = &self.layout;
        let (www, etc, data, logs) = (l.www(), l.etc(), l.data(), l.logs());
        let paths = vhost::Paths { www: &www, etc: &etc, data: &data, logs: &logs };
        let port = self.config.web.http_port;

        // nginx
        let nginx = etc.join("nginx");
        let pools = &self.php.pools;
        write(&nginx.join("nginx.conf"), &vhost::nginx_main(&paths, port, pools))?;
        write(&nginx.join("mime.types"), vhost::MIME_TYPES_NGINX)?;
        write(&nginx.join("fastcgi_params"), vhost::NGINX_FASTCGI_PARAMS)?;
        clear_dir(&nginx.join("sites"))?;
        for p in &self.projects {
            let fcgi = self.fastcgi_port(p);
            let body = vhost::nginx_site(p, port, fcgi, &etc);
            write(&nginx.join("sites").join(format!("{}.conf", p.name)), &body)?;
        }

        // Apache
        let apache = etc.join("apache");
        let apache_dir = self
            .layout
            .pick_version("apache", self.config.web.version.as_deref())
            .map(|v| self.layout.tool_dir("apache", &v))
            .unwrap_or_else(|| self.layout.bin().join("apache"));
        let extra: Vec<u16> = self.projects.iter().filter_map(|p| p.port).collect();
        let main = vhost::apache_main(&paths, &apache_dir, port, &extra, pools);
        write(&apache.join("httpd.conf"), &main)?;
        write(&apache.join("mime.types"), &vhost::mime_types_apache())?;
        clear_dir(&apache.join("sites"))?;
        for p in &self.projects {
            let body = vhost::apache_site(p, port, self.fastcgi_port(p));
            write(&apache.join("sites").join(format!("{}.conf", p.name)), &body)?;
        }
        Ok(())
    }

    fn fastcgi_port(&self, p: &Project) -> Option<u16> {
        if p.kind == ProjectKind::Static {
            None
        } else {
            self.php.pool_for(&p.name).map(|pool| pool.port)
        }
    }

    fn build_specs(&self) -> Vec<ServiceSpec> {
        let l = &self.layout;
        let c = &self.config;
        let logs = l.logs();
        let data = l.data();
        let mut out = vec![];

        // Servidor web
        let web_version = |tool: &str| {
            l.pick_version(tool, c.web.version.as_deref())
                .unwrap_or_else(|| "não instalado".into())
        };
        match c.web.server {
            WebServer::Nginx => {
                let v = web_version("nginx");
                let dir = l.tool_dir("nginx", &v);
                let program = find_bin(&dir, &["", "sbin"], "nginx");
                let mut args = vec![
                    "-p".into(),
                    fwd(&data.join("nginx")) + "/",
                    "-c".into(),
                    fwd(&l.etc().join("nginx/nginx.conf")),
                ];
                if !cfg!(windows) {
                    args.extend(["-g".into(), "daemon off;".into()]);
                }
                let mut stop_args = args.clone();
                stop_args.extend(["-s".into(), "stop".into()]);
                out.push(ServiceSpec {
                    id: "nginx".into(),
                    label: "Nginx".into(),
                    version: v,
                    program: program.clone(),
                    args,
                    instances: vec![],
                    env: vec![],
                    port: Some(c.web.http_port),
                    log: logs.join("nginx-console.log"),
                    init: None,
                    stop: Some(Aux { program, args: stop_args, unless_exists: None }),
                });
            }
            WebServer::Apache => {
                let v = web_version("apache");
                let dir = l.tool_dir("apache", &v);
                let program = find_bin(&dir, &["bin", ""], "httpd");
                let mut args = vec![
                    "-f".into(),
                    fwd(&l.etc().join("apache/httpd.conf")),
                    "-d".into(),
                    fwd(&dir),
                ];
                if !cfg!(windows) {
                    args.push("-DFOREGROUND".into());
                }
                let mut stop_args = args.clone();
                stop_args.extend(["-k".into(), "stop".into()]);
                out.push(ServiceSpec {
                    id: "apache".into(),
                    label: "Apache".into(),
                    version: v,
                    program: program.clone(),
                    args,
                    instances: vec![],
                    env: vec![],
                    port: Some(c.web.http_port),
                    log: logs.join("apache-console.log"),
                    init: None,
                    stop: Some(Aux { program, args: stop_args, unless_exists: None }),
                });
            }
        }

        // Por versão em uso, `workers` php-cgi, cada um na sua porta: o
        // php-cgi atende uma requisição por vez e no Windows não cria filhos.
        for pool in &self.php.pools {
            let dir = l.tool_dir("php", &pool.version);
            let mut args = vec![];
            let ini = dir.join("php.ini");
            if ini.is_file() {
                args.extend(["-c".into(), fwd(&ini)]);
            }
            out.push(ServiceSpec {
                id: format!("php-{}", pool.version),
                label: format!("PHP {}", pool.version),
                version: pool.version.clone(),
                program: find_bin(&dir, &["", "bin"], "php-cgi"),
                args,
                instances: pool
                    .ports()
                    .map(|port| vec!["-b".into(), format!("127.0.0.1:{port}")])
                    .collect(),
                // Sem isso o php-cgi encerra sozinho após 500 requisições.
                env: vec![("PHP_FCGI_MAX_REQUESTS".into(), "0".into())],
                port: Some(pool.port),
                log: logs.join(format!("php-{}.log", pool.version)),
                init: None,
                stop: None,
            });
        }

        // MySQL
        if c.mysql.enabled {
            let v = l
                .pick_version("mysql", c.mysql.version.as_deref())
                .unwrap_or_else(|| "não instalado".into());
            let dir = l.tool_dir("mysql", &v);
            let datadir = data.join("mysql");
            let program = find_bin(&dir, &["bin", ""], "mysqld");
            let base = vec![
                "--no-defaults".to_string(),
                format!("--basedir={}", fwd(&dir)),
                format!("--datadir={}", fwd(&datadir)),
            ];
            let mut args = base.clone();
            args.extend([
                format!("--port={}", c.mysql.port),
                "--bind-address=127.0.0.1".into(),
            ]);
            if cfg!(windows) {
                args.push("--console".into());
            }
            let mut init_args = base;
            init_args.push("--initialize-insecure".into());
            out.push(ServiceSpec {
                id: "mysql".into(),
                label: "MySQL".into(),
                version: v,
                program: program.clone(),
                args,
                instances: vec![],
                env: vec![],
                port: Some(c.mysql.port),
                log: logs.join("mysql.log"),
                init: Some(Aux {
                    program,
                    args: init_args,
                    unless_exists: Some(datadir.join("mysql")),
                }),
                stop: Some(Aux {
                    program: find_bin(&dir, &["bin", ""], "mysqladmin"),
                    args: vec![
                        "-u".into(),
                        "root".into(),
                        "-h".into(),
                        "127.0.0.1".into(),
                        format!("--port={}", c.mysql.port),
                        "shutdown".into(),
                    ],
                    unless_exists: None,
                }),
            });
        }

        // Mailpit: captura os e-mails que os projetos enviam
        if c.mailpit.enabled {
            let v = l
                .pick_version("mailpit", None)
                .unwrap_or_else(|| "não instalado".into());
            let dir = l.tool_dir("mailpit", &v);
            out.push(ServiceSpec {
                id: "mailpit".into(),
                label: "Mailpit".into(),
                version: v,
                program: find_bin(&dir, &[""], "mailpit"),
                args: vec![
                    "--smtp".into(),
                    format!("127.0.0.1:{}", c.mailpit.smtp_port),
                    "--listen".into(),
                    format!("127.0.0.1:{}", c.mailpit.ui_port),
                    "--database".into(),
                    fwd(&data.join("mailpit.db")),
                ],
                instances: vec![],
                env: vec![],
                port: Some(c.mailpit.smtp_port),
                log: logs.join("mailpit.log"),
                init: None,
                stop: None,
            });
        }
        out
    }
}

fn find_bin(dir: &Path, subdirs: &[&str], name: &str) -> PathBuf {
    let candidates: Vec<PathBuf> = subdirs.iter().map(|s| dir.join(s).join(exe(name))).collect();
    first_existing(&candidates).unwrap_or_else(|| candidates[0].clone())
}

fn write(path: &Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    std::fs::write(path, text).map_err(|e| Error::io(path, e))
}

/// Apaga os `.conf` gerados (para sumir o vhost de projetos removidos).
fn clear_dir(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    for entry in std::fs::read_dir(dir).map_err(|e| Error::io(dir, e))?.flatten() {
        let p = entry.path();
        if p.extension().is_some_and(|x| x == "conf") {
            std::fs::remove_file(&p).map_err(|e| Error::io(&p, e))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn engine() -> (tempfile::TempDir, Engine) {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("ninho.toml"), "manage_hosts = false\n").unwrap();
        for v in ["8.3.14", "7.4.33"] {
            fs::create_dir_all(dir.path().join("bin/php").join(v)).unwrap();
        }
        let e = Engine::open(dir.path()).unwrap();
        (dir, e)
    }

    #[test]
    fn troca_php_do_projeto() {
        let (dir, mut e) = engine();
        let site = dir.path().join("www/site");
        fs::create_dir_all(&site).unwrap();
        fs::write(site.join("index.php"), "").unwrap();

        e.set_project_php("site", Some("7.4.33")).unwrap();
        let snap = e.snapshot();
        assert_eq!(snap.projects[0].php.as_deref(), Some("7.4.33"));
        assert_eq!(snap.projects[0].php_wanted.as_deref(), Some("7.4.33"));
        assert_eq!(snap.php_default.as_deref(), Some("8.3.14"));
        let conf = fs::read_to_string(dir.path().join("etc/nginx/sites/site.conf")).unwrap();
        assert!(conf.contains("fastcgi_pass php_9104;"), "{conf}");

        e.set_project_php("site", None).unwrap();
        assert_eq!(e.snapshot().projects[0].php.as_deref(), Some("8.3.14"));
        assert!(!site.join(".ninho.toml").exists());

        assert!(e.set_project_php("site", Some("5.6")).is_err());
        assert!(e.set_project_php("nao-existe", None).is_err());
    }

    #[test]
    fn troca_node_do_projeto() {
        let (dir, mut e) = engine();
        let site = dir.path().join("www/site");
        fs::create_dir_all(&site).unwrap();
        fs::write(site.join(".ninho.toml"), "php = \"7.4.33\"\n").unwrap();

        // Sem Node no Ninho: nada a escolher.
        assert_eq!(e.snapshot().projects[0].node, None);

        for v in ["14.21.3", "12.22.12"] {
            fs::create_dir_all(dir.path().join("bin/node").join(v)).unwrap();
        }
        let snap = e.snapshot();
        assert_eq!(snap.node_default.as_deref(), Some("14.21.3"));
        assert_eq!(snap.projects[0].node.as_deref(), Some("14.21.3"));

        e.set_project_node("site", Some("12.22.12")).unwrap();
        let p = &e.snapshot().projects[0];
        assert_eq!(p.node.as_deref(), Some("12.22.12"));
        assert_eq!(p.php_wanted.as_deref(), Some("7.4.33"), "o php continua lá");

        // Prefixo no .ninho.toml escrito à mão.
        fs::write(site.join(".ninho.toml"), "node = \"14\"\n").unwrap();
        assert_eq!(e.snapshot().projects[0].node.as_deref(), Some("14.21.3"));

        e.set_project_node("site", None).unwrap();
        assert!(!site.join(".ninho.toml").exists());
        assert!(e.set_project_node("site", Some("16.0.0")).is_err());
    }

    #[test]
    fn porta_por_projeto() {
        let (dir, mut e) = engine();
        let www = dir.path().join("www");
        for p in ["x", "y"] {
            fs::create_dir_all(www.join(p)).unwrap();
            fs::write(www.join(p).join("index.php"), "").unwrap();
        }

        e.set_project_port("x", Some(9090)).unwrap();
        let snap = e.snapshot();
        assert_eq!(snap.projects[0].port, Some(9090));
        assert_eq!(snap.projects[0].port_url.as_deref(), Some("http://localhost:9090"));
        let conf = fs::read_to_string(dir.path().join("etc/nginx/sites/x.conf")).unwrap();
        assert!(conf.contains("listen 9090;"), "{conf}");
        let httpd = fs::read_to_string(dir.path().join("etc/apache/httpd.conf")).unwrap();
        assert!(httpd.contains("Listen 9090"), "{httpd}");

        // Portas ocupadas: outro projeto, servidor web, MySQL, PHP.
        let erro = e.set_project_port("y", Some(9090)).unwrap_err().to_string();
        assert!(erro.contains("do projeto x"), "{erro}");
        // 2 PHPs instalados × 4 workers: 9100–9107.
        for porta in [80, 3306, 9100, 9107, 0] {
            assert!(e.set_project_port("y", Some(porta)).is_err(), "{porta}");
        }
        e.set_project_port("y", Some(9108)).unwrap();
        e.set_project_port("y", Some(9091)).unwrap();
        // Mudar a porta do próprio projeto não conflita com ela mesma.
        e.set_project_port("y", Some(9091)).unwrap();

        // Conflito escrito à mão vira aviso.
        fs::write(www.join("y/.ninho.toml"), "port = 9090\n").unwrap();
        assert!(e.snapshot().warnings.iter().any(|w| w.contains("9090")));

        e.set_project_port("x", None).unwrap();
        assert!(!www.join("x/.ninho.toml").exists());
        assert_eq!(e.snapshot().projects[0].port, None);
    }

    #[test]
    fn gera_configs_por_projeto() {
        let (dir, mut e) = engine();
        let www = dir.path().join("www");
        fs::create_dir_all(www.join("loja/public")).unwrap();
        fs::create_dir_all(www.join("legado")).unwrap();
        fs::write(www.join("legado/index.php"), "").unwrap();
        fs::write(www.join("legado/.ninho.toml"), "php = \"7.4\"\n").unwrap();
        e.apply().unwrap();

        let legado = fs::read_to_string(dir.path().join("etc/nginx/sites/legado.conf")).unwrap();
        assert!(legado.contains("fastcgi_pass php_9104;"), "{legado}");
        let main = fs::read_to_string(dir.path().join("etc/nginx/nginx.conf")).unwrap();
        for port in 9100..9108 {
            assert!(main.contains(&format!("server 127.0.0.1:{port};")), "{main}");
        }
        // loja não tem PHP (é estática), então não ganha bloco PHP
        let loja = fs::read_to_string(dir.path().join("etc/nginx/sites/loja.conf")).unwrap();
        assert!(!loja.contains("fastcgi_pass"));

        let snap = e.snapshot();
        let ids: Vec<_> = snap.services.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["nginx", "php-8.3.14", "php-7.4.33", "mysql", "mailpit"]);
        assert_eq!(snap.services[0].status, Status::Missing);
    }

    #[test]
    fn um_php_cgi_por_worker() {
        let (dir, mut e) = engine();
        fs::write(dir.path().join("ninho.toml"), "manage_hosts = false\n[php]\nworkers = 2\n").unwrap();
        fs::create_dir_all(dir.path().join("www/site")).unwrap();
        fs::write(dir.path().join("www/site/index.php"), "").unwrap();
        e.apply().unwrap();

        let php = e.spec("php-8.3.14").unwrap();
        let ports: Vec<String> = php.instances.iter().map(|a| a.join(" ")).collect();
        assert_eq!(ports, ["-b 127.0.0.1:9100", "-b 127.0.0.1:9101"]);
        assert!(!php.args.contains(&"-b".to_string()), "a porta vai só por processo");
    }

    #[test]
    fn remove_vhost_de_projeto_apagado() {
        let (dir, mut e) = engine();
        let p = dir.path().join("www/temp");
        fs::create_dir_all(&p).unwrap();
        e.apply().unwrap();
        let conf = dir.path().join("etc/nginx/sites/temp.conf");
        assert!(conf.exists());
        fs::remove_dir_all(&p).unwrap();
        e.apply().unwrap();
        assert!(!conf.exists());
    }

    #[test]
    fn cria_projeto_em_branco() {
        let (dir, mut e) = engine();
        project::scaffold(&dir.path().join("www"), "meu-site", project::Template::Blank, None).unwrap();
        e.apply().unwrap();
        let snap = e.snapshot();
        assert_eq!(snap.projects[0].domain, "meu-site.test");
        assert_eq!(snap.projects[0].php.as_deref(), Some("8.3.14"));
    }
}
