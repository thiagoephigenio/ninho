//! Núcleo do Ninho.
//!
//! Tudo aqui é independente da interface: o app Tauri e uma futura CLI
//! usam a mesma `Engine`.

pub mod config;
pub mod engine;
pub mod git;
pub mod hosts;
pub mod layout;
pub mod php;
pub mod project;
pub mod services;
pub mod terminal;
pub mod vhost;

pub use config::{Config, WebServer};
pub use engine::{Engine, Snapshot};
pub use layout::Layout;
pub use project::Project;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("erro de E/S em {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("ninho.toml inválido: {0}")]
    Config(#[from] toml::de::Error),
    #[error("{0}")]
    Other(String),
}

impl Error {
    pub fn io(path: impl AsRef<std::path::Path>, source: std::io::Error) -> Self {
        Error::Io {
            path: path.as_ref().display().to_string(),
            source,
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Caminho com barras normais: nginx e Apache aceitam isso também no Windows.
pub(crate) fn fwd(path: &std::path::Path) -> String {
    path.display().to_string().replace('\\', "/")
}
