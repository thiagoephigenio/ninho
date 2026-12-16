use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::{Error, Result};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum WebServer {
    Nginx,
    Apache,
}

/// Conteúdo de `ninho.toml`, na raiz do Ninho. Todo campo tem padrão,
/// então um arquivo vazio (ou ausente) é válido.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Domínio de topo dos projetos: `blog` vira `blog.test`.
    pub tld: String,
    pub web: WebConfig,
    pub php: PhpConfig,
    pub mysql: MysqlConfig,
    pub mailpit: MailpitConfig,
    /// Escrever as entradas dos projetos no arquivo hosts do sistema.
    pub manage_hosts: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WebConfig {
    pub server: WebServer,
    /// Versão em `bin/<servidor>/<versão>`. Vazio = a mais nova instalada.
    pub version: Option<String>,
    pub http_port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PhpConfig {
    /// Versão padrão. Vazio = a mais nova instalada.
    pub default_version: Option<String>,
    /// Cada versão instalada reserva `workers` portas a partir daqui
    /// (versão de índice i: base + i × workers).
    pub fastcgi_base_port: u16,
    /// Quantos php-cgi sobem por versão. Cada um atende uma requisição por
    /// vez (no Windows o php-cgi não cria filhos), então com 1 só um site
    /// que chama a si mesmo via HTTP trava até o timeout do servidor web.
    pub workers: u16,
}

impl PhpConfig {
    /// `workers` nunca abaixo de 1.
    pub fn workers(&self) -> u16 {
        self.workers.max(1)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MysqlConfig {
    pub enabled: bool,
    pub version: Option<String>,
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MailpitConfig {
    pub enabled: bool,
    pub smtp_port: u16,
    pub ui_port: u16,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            tld: "test".into(),
            web: WebConfig::default(),
            php: PhpConfig::default(),
            mysql: MysqlConfig::default(),
            mailpit: MailpitConfig::default(),
            manage_hosts: true,
        }
    }
}

impl Default for WebConfig {
    fn default() -> Self {
        Self {
            server: WebServer::Nginx,
            version: None,
            http_port: 80,
        }
    }
}

impl Default for PhpConfig {
    fn default() -> Self {
        Self {
            default_version: None,
            fastcgi_base_port: 9100,
            workers: 4,
        }
    }
}

impl Default for MysqlConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            version: None,
            port: 3306,
        }
    }
}

impl Default for MailpitConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            smtp_port: 1025,
            ui_port: 8025,
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self> {
        Ok(toml::from_str(text)?)
    }

    /// Lê o arquivo; se não existir, cria um com os valores padrão.
    pub fn load_or_create(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let cfg = Self::default();
                cfg.save(path)?;
                Ok(cfg)
            }
            Err(e) => Err(Error::io(path, e)),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let body = toml::to_string_pretty(self).map_err(|e| Error::Other(e.to_string()))?;
        let text = format!("# Configuração do Ninho. Apague um campo para voltar ao padrão.\n\n{body}");
        std::fs::write(path, text).map_err(|e| Error::io(path, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arquivo_vazio_usa_padroes() {
        let cfg = Config::parse("").unwrap();
        assert_eq!(cfg.tld, "test");
        assert_eq!(cfg.web.server, WebServer::Nginx);
        assert_eq!(cfg.mysql.port, 3306);
    }

    #[test]
    fn sobrescreve_so_o_que_foi_informado() {
        let cfg = Config::parse("tld = \"local\"\n[web]\nserver = \"apache\"\nhttp_port = 8080\n").unwrap();
        assert_eq!(cfg.tld, "local");
        assert_eq!(cfg.web.server, WebServer::Apache);
        assert_eq!(cfg.web.http_port, 8080);
        assert_eq!(cfg.php.fastcgi_base_port, 9100);
        assert_eq!(cfg.php.workers(), 4);
    }

    #[test]
    fn workers_nunca_abaixo_de_um() {
        let cfg = Config::parse("[php]\nworkers = 0\n").unwrap();
        assert_eq!(cfg.php.workers(), 1);
    }

    #[test]
    fn ida_e_volta_pelo_disco() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ninho.toml");
        let criado = Config::load_or_create(&path).unwrap();
        let lido = Config::load_or_create(&path).unwrap();
        assert_eq!(criado.tld, lido.tld);
        assert_eq!(criado.mailpit.ui_port, lido.mailpit.ui_port);
    }
}
