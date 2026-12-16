//! Geração das configurações do nginx e do Apache.
//!
//! As funções aqui são puras (recebem dados, devolvem texto), o que deixa
//! fácil testar e trocar os modelos.

use std::path::Path;

use crate::fwd;
use crate::php::PhpPool;
use crate::project::Project;

/// Nome do upstream (nginx) / balancer (Apache) de um pool, pela porta do
/// primeiro php-cgi. Os sites apontam para ele, não para uma porta.
pub fn php_upstream(first_port: u16) -> String {
    format!("php_{first_port}")
}

pub struct Paths<'a> {
    pub www: &'a Path,
    pub etc: &'a Path,
    pub data: &'a Path,
    pub logs: &'a Path,
}

// ---------------------------------------------------------------- nginx

pub fn nginx_main(p: &Paths, http_port: u16, pools: &[PhpPool]) -> String {
    let etc = fwd(&p.etc.join("nginx"));
    let data = fwd(&p.data.join("nginx"));
    let logs = fwd(p.logs);
    let www = fwd(p.www);
    // least_conn: um php-cgi atende uma requisição por vez, então a próxima
    // vai para o menos ocupado (inclusive quando o site chama a si mesmo).
    let upstreams: String = pools
        .iter()
        .map(|pool| {
            let servers: String = pool
                .ports()
                .map(|port| format!("        server 127.0.0.1:{port};\n"))
                .collect();
            format!(
                "    # PHP {v}\n    upstream {name} {{\n        least_conn;\n{servers}    }}\n\n",
                v = pool.version,
                name = php_upstream(pool.port)
            )
        })
        .collect();
    format!(
        r#"# Gerado pelo Ninho. Alterações aqui são sobrescritas.
worker_processes 1;
error_log "{logs}/nginx-error.log";
pid "{data}/nginx.pid";

events {{
    worker_connections 1024;
}}

http {{
    include "{etc}/mime.types";
    default_type application/octet-stream;
    sendfile on;
    keepalive_timeout 65;
    client_max_body_size 256m;
    server_names_hash_bucket_size 128;
    access_log "{logs}/nginx-access.log";

    client_body_temp_path "{data}/temp/client_body";
    proxy_temp_path "{data}/temp/proxy";
    fastcgi_temp_path "{data}/temp/fastcgi";
    uwsgi_temp_path "{data}/temp/uwsgi";
    scgi_temp_path "{data}/temp/scgi";

{upstreams}    # http://localhost lista os projetos
    server {{
        listen {http_port} default_server;
        listen [::]:{http_port} default_server;
        server_name localhost;
        root "{www}";
        autoindex on;
    }}

    include "{etc}/sites/*.conf";
}}
"#
    )
}

pub fn nginx_site(project: &Project, http_port: u16, fastcgi_port: Option<u16>, etc: &Path) -> String {
    let root = fwd(&project.docroot);
    let domain = &project.domain;
    let params = fwd(&etc.join("nginx/fastcgi_params"));
    let (fallback, php) = match fastcgi_port.map(php_upstream) {
        Some(upstream) => (
            "/index.php?$query_string",
            format!(
                r#"
    location ~ \.php$ {{
        try_files $uri =404;
        fastcgi_split_path_info ^(.+\.php)(/.+)$;
        fastcgi_pass {upstream};
        fastcgi_index index.php;
        include "{params}";
        fastcgi_param SCRIPT_FILENAME $document_root$fastcgi_script_name;
    }}
"#
            ),
        ),
        None => ("=404", String::new()),
    };
    // Único server nessa porta: atende localhost, IP da rede etc.
    let extra = project
        .port
        .map(|p| format!("    listen {p};\n    listen [::]:{p};\n"))
        .unwrap_or_default();
    format!(
        r#"# {name} — gerado pelo Ninho
server {{
    listen {http_port};
    listen [::]:{http_port};
{extra}    server_name {domain} *.{domain};
    root "{root}";
    index index.php index.html index.htm;
    charset utf-8;

    location / {{
        try_files $uri $uri/ {fallback};
    }}
{php}
    location ~ /\.(?!well-known) {{
        deny all;
    }}
}}
"#,
        name = project.name
    )
}

pub const NGINX_FASTCGI_PARAMS: &str = r#"fastcgi_param  QUERY_STRING       $query_string;
fastcgi_param  REQUEST_METHOD     $request_method;
fastcgi_param  CONTENT_TYPE       $content_type;
fastcgi_param  CONTENT_LENGTH     $content_length;
fastcgi_param  SCRIPT_NAME        $fastcgi_script_name;
fastcgi_param  REQUEST_URI        $request_uri;
fastcgi_param  DOCUMENT_URI       $document_uri;
fastcgi_param  DOCUMENT_ROOT      $document_root;
fastcgi_param  SERVER_PROTOCOL    $server_protocol;
fastcgi_param  REQUEST_SCHEME     $scheme;
fastcgi_param  HTTPS              $https if_not_empty;
fastcgi_param  GATEWAY_INTERFACE  CGI/1.1;
fastcgi_param  SERVER_SOFTWARE    nginx/$nginx_version;
fastcgi_param  REMOTE_ADDR        $remote_addr;
fastcgi_param  REMOTE_PORT        $remote_port;
fastcgi_param  SERVER_ADDR        $server_addr;
fastcgi_param  SERVER_PORT        $server_port;
fastcgi_param  SERVER_NAME        $server_name;
fastcgi_param  PATH_INFO          $fastcgi_path_info;
fastcgi_param  REDIRECT_STATUS    200;
"#;

/// Tipos MIME mais comuns. O arquivo é nosso para não depender de onde
/// cada distribuição do nginx/Apache guarda o dela.
pub const MIME_TYPES_NGINX: &str = r#"types {
    text/html                     html htm;
    text/css                      css;
    text/plain                    txt;
    text/xml                      xml;
    application/javascript        js mjs;
    application/json              json map;
    application/wasm              wasm;
    application/pdf               pdf;
    application/zip               zip;
    image/png                     png;
    image/jpeg                    jpeg jpg;
    image/gif                     gif;
    image/webp                    webp;
    image/avif                    avif;
    image/svg+xml                 svg svgz;
    image/x-icon                  ico;
    font/woff                     woff;
    font/woff2                    woff2;
    font/ttf                      ttf;
    audio/mpeg                    mp3;
    video/mp4                     mp4;
    video/webm                    webm;
}
"#;

// ---------------------------------------------------------------- Apache

/// `extra_ports`: portas próprias de projetos (`port` no `.ninho.toml`).
pub fn apache_main(
    p: &Paths,
    apache_dir: &Path,
    http_port: u16,
    extra_ports: &[u16],
    pools: &[PhpPool],
) -> String {
    let server_root = fwd(apache_dir);
    let etc = fwd(&p.etc.join("apache"));
    let data = fwd(p.data);
    let logs = fwd(p.logs);
    let www = fwd(p.www);
    let mut modules = vec![
        "authz_core", "authz_host", "alias", "autoindex", "dir", "mime", "log_config",
        "rewrite", "headers", "setenvif", "proxy", "proxy_fcgi",
        // Balanceador entre os php-cgi de cada versão.
        "proxy_balancer", "lbmethod_bybusyness", "slotmem_shm",
    ];
    if !cfg!(windows) {
        // No Windows o MPM (winnt) já vem embutido no httpd.exe.
        modules.extend(["mpm_event", "unixd"]);
    }
    let load: String = modules
        .iter()
        .map(|m| format!("LoadModule {m}_module modules/mod_{m}.so\n"))
        .collect();
    let listen: String = std::iter::once(http_port)
        .chain(extra_ports.iter().copied())
        .map(|port| format!("Listen {port}\n"))
        .collect();
    // bybusyness: manda para o php-cgi com menos requisições em andamento.
    let balancers: String = pools
        .iter()
        .map(|pool| {
            let members: String = pool
                .ports()
                .map(|port| format!("    BalancerMember \"fcgi://127.0.0.1:{port}\"\n"))
                .collect();
            format!(
                "# PHP {v}\n<Proxy \"balancer://{name}\">\n{members}    ProxySet lbmethod=bybusyness\n</Proxy>\n\n",
                v = pool.version,
                name = php_upstream(pool.port)
            )
        })
        .collect();
    format!(
        r#"# Gerado pelo Ninho. Alterações aqui são sobrescritas.
ServerRoot "{server_root}"
{listen}{load}
ServerName localhost
PidFile "{data}/apache.pid"
ErrorLog "{logs}/apache-error.log"
LogFormat "%h %l %u %t \"%r\" %>s %b" common
CustomLog "{logs}/apache-access.log" common
TypesConfig "{etc}/mime.types"
DirectoryIndex index.php index.html index.htm

<Directory />
    AllowOverride None
    Require all denied
</Directory>

# http://localhost lista os projetos
<VirtualHost *:{http_port}>
    ServerName localhost
    DocumentRoot "{www}"
    <Directory "{www}">
        Options Indexes FollowSymLinks
        AllowOverride None
        Require all granted
    </Directory>
</VirtualHost>

{balancers}IncludeOptional "{etc}/sites/*.conf"
"#
    )
}

pub fn apache_site(project: &Project, http_port: u16, fastcgi_port: Option<u16>) -> String {
    let root = fwd(&project.docroot);
    let domain = &project.domain;
    let php = fastcgi_port
        .map(|port| {
            format!(
                "    <FilesMatch \"\\.php$\">\n        SetHandler \"proxy:balancer://{}\"\n    </FilesMatch>\n",
                php_upstream(port)
            )
        })
        .unwrap_or_default();
    let extra = project.port.map(|p| format!(" *:{p}")).unwrap_or_default();
    format!(
        r#"# {name} — gerado pelo Ninho
<VirtualHost *:{http_port}{extra}>
    ServerName {domain}
    ServerAlias *.{domain}
    DocumentRoot "{root}"
    <Directory "{root}">
        Options Indexes FollowSymLinks
        AllowOverride All
        Require all granted
    </Directory>
{php}</VirtualHost>
"#,
        name = project.name
    )
}

/// Mesmo conteúdo de `MIME_TYPES_NGINX`, no formato do Apache.
pub fn mime_types_apache() -> String {
    MIME_TYPES_NGINX
        .lines()
        .filter(|l| l.trim_end().ends_with(';'))
        .map(|l| l.trim().trim_end_matches(';').to_string() + "\n")
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::ProjectKind;
    use std::path::PathBuf;

    fn loja() -> Project {
        Project {
            name: "loja".into(),
            domain: "loja.test".into(),
            path: PathBuf::from("/n/www/loja"),
            docroot: PathBuf::from("/n/www/loja/public"),
            kind: ProjectKind::Laravel,
            php_wanted: None,
            node_wanted: None,
            port: None,
        }
    }

    fn paths() -> Paths<'static> {
        Paths {
            www: Path::new("/n/www"),
            etc: Path::new("/n/etc"),
            data: Path::new("/n/data"),
            logs: Path::new("/n/logs"),
        }
    }

    fn pool() -> PhpPool {
        PhpPool { version: "8.5.13".into(), port: 9100, workers: 3 }
    }

    #[test]
    fn nginx_com_php() {
        let s = nginx_site(&loja(), 80, Some(9101), Path::new("/n/etc"));
        assert!(s.contains("server_name loja.test *.loja.test;"));
        assert!(s.contains("root \"/n/www/loja/public\";"));
        assert!(s.contains("fastcgi_pass php_9101;"));
        assert!(s.contains("/index.php?$query_string"));
    }

    #[test]
    fn nginx_upstream_com_todos_os_workers() {
        let m = nginx_main(&paths(), 80, &[pool()]);
        assert!(
            m.contains(
                "    upstream php_9100 {\n        least_conn;\n        server 127.0.0.1:9100;\n        server 127.0.0.1:9101;\n        server 127.0.0.1:9102;\n    }\n"
            ),
            "{m}"
        );
        // O upstream precisa vir antes dos sites que o usam.
        assert!(m.find("upstream php_9100").unwrap() < m.find("sites/*.conf").unwrap());
        assert!(!nginx_main(&paths(), 80, &[]).contains("upstream"));
    }

    #[test]
    fn apache_balancer_com_todos_os_workers() {
        let m = apache_main(&paths(), Path::new("/n/bin/apache"), 80, &[], &[pool()]);
        for port in [9100, 9101, 9102] {
            assert!(m.contains(&format!("BalancerMember \"fcgi://127.0.0.1:{port}\"")), "{m}");
        }
        assert!(m.contains("<Proxy \"balancer://php_9100\">"), "{m}");
        assert!(m.contains("ProxySet lbmethod=bybusyness"), "{m}");
        assert!(m.contains("LoadModule proxy_balancer_module"), "{m}");
        assert!(m.contains("LoadModule lbmethod_bybusyness_module"), "{m}");
        assert!(m.contains("LoadModule slotmem_shm_module"), "{m}");
    }

    #[test]
    fn nginx_sem_php() {
        let s = nginx_site(&loja(), 8080, None, Path::new("/n/etc"));
        assert!(s.contains("listen 8080;"));
        // O hosts também aponta o domínio para ::1.
        assert!(s.contains("listen [::]:8080;"));
        assert!(!s.contains("fastcgi_pass"));
        assert!(s.contains("try_files $uri $uri/ =404;"));
    }

    #[test]
    fn apache_vhost() {
        let s = apache_site(&loja(), 80, Some(9100));
        assert!(s.contains("ServerName loja.test"));
        assert!(s.contains("SetHandler \"proxy:balancer://php_9100\""), "{s}");
    }

    #[test]
    fn porta_propria_do_projeto() {
        let p = Project { port: Some(9090), ..loja() };
        let s = nginx_site(&p, 80, Some(9100), Path::new("/n/etc"));
        assert!(s.contains("listen 80;"));
        assert!(s.contains("listen 9090;"));
        assert!(s.contains("listen [::]:9090;"));

        let s = apache_site(&p, 80, Some(9100));
        assert!(s.contains("<VirtualHost *:80 *:9090>"), "{s}");
        let m = apache_main(&paths(), Path::new("/n/bin/apache"), 80, &[9090], &[]);
        assert!(m.contains("Listen 80\nListen 9090\n"), "{m}");

        // Sem porta própria, nada muda.
        assert!(!nginx_site(&loja(), 80, None, Path::new("/n/etc")).contains("9090"));
    }

    #[test]
    fn mime_apache() {
        let m = mime_types_apache();
        assert!(m.contains("text/css                      css\n"));
        assert!(!m.contains('{'));
    }
}
