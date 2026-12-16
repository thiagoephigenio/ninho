# Ninho

Ambiente de desenvolvimento local no estilo do Laragon, escrito do zero em
**Tauri 2 (Rust + interface web)**. Ele sobe nginx ou Apache, PHP, MySQL e
Mailpit, e transforma cada pasta de `www/` em um site `http://<pasta>.test`.

O que ele já faz melhor que o Laragon:

- **PHP por projeto.** Um `.ninho.toml` no projeto com `php = "7.4"` e aquele
  site roda no PHP 7.4, enquanto os outros seguem no padrão. Cada versão em uso
  sobe seus próprios `php-cgi` (4 por padrão), e o servidor web divide as
  requisições entre eles.
- **Clonar do Git** direto para `www/` (usa o Git instalado, inclusive o login
  dos repositórios privados).
- **Node por projeto**, do mesmo jeito (`node = "14"`). O botão *Terminal* do
  projeto abre um console com o PHP e o Node dele no PATH.
- **Terminal dentro da janela**, com abas como no VS Code (Ctrl+`): PowerShell
  na pasta do projeto, com o PHP e o Node dele. Dá para duplicar a aba ou abrir
  outra em qualquer projeto; o terminal externo continua no botão ao lado.
- **Configuração em texto** (`ninho.toml`) que dá para versionar.
- **Núcleo separado da interface** (`crates/ninho-core`): a mesma lógica serve
  para uma CLI futura e é coberta por testes.
- **Multiplataforma** desde a base (o Laragon é só Windows).
- **Mexe só no próprio bloco do arquivo hosts**, entre marcadores, sem tocar
  no resto.

## Estrutura do repositório

```text
crates/ninho-core/   núcleo em Rust (sem dependência de interface)
  src/config.rs      ninho.toml
  src/layout.rs      pastas e versões instaladas
  src/project.rs     descoberta de projetos, .ninho.toml, criação de projeto
  src/php.rs         qual PHP cada projeto usa e em que porta
  src/vhost.rs       geração das configs do nginx e do Apache
  src/hosts.rs       bloco do Ninho no arquivo hosts
  src/services.rs    supervisor de processos
  src/engine.rs      junta tudo
  examples/headless.rs  roda sem interface (bom para testar)
src-tauri/           app desktop: comandos, bandeja do sistema, janela
ui/                  interface (React + Vite + Tailwind + shadcn/ui)
docs/ESPECIFICACAO.md  especificação do MVP
```

## Rodar em desenvolvimento

Pré-requisitos no Windows: [Rust](https://rustup.rs), as *Build Tools* do
Visual Studio (C++), o WebView2 (já vem no Windows 11) e o Node.js (interface
e CLI do Tauri).

```bash
npm --prefix ui install         # uma vez: dependências da interface
npx @tauri-apps/cli@2 dev      # abre o app com recarga automática
npx @tauri-apps/cli@2 build    # gera o instalador (.msi / .exe)
cargo test -p ninho-core       # testes do núcleo
```

Por padrão o Ninho usa `C:\ninho` (Windows) ou `~/ninho` (demais). Para usar
outra pasta, defina a variável `NINHO_ROOT`.

## Instalar os binários

Nesta versão os binários são baixados à mão (o download automático está no
roadmap). Cada ferramenta vai em `bin/<ferramenta>/<versão>/`:

| Ferramenta | Onde baixar (Windows) | Arquivo esperado |
|---|---|---|
| nginx | nginx.org → *Stable version*, zip | `bin/nginx/1.27.3/nginx.exe` |
| PHP | windows.php.net → **Non Thread Safe**, x64, zip | `bin/php/8.3.14/php-cgi.exe` |
| MySQL | dev.mysql.com → *ZIP Archive* | `bin/mysql/8.4.3/bin/mysqld.exe` |
| Apache | apachelounge.com | `bin/apache/2.4.62/bin/httpd.exe` |
| Mailpit | github.com/axllent/mailpit/releases | `bin/mailpit/1.21.0/mailpit.exe` |
| Node | nodejs.org/dist → `node-v<versão>-win-x64.zip` | `bin/node/14.21.3/node.exe` |
| Cmder (opcional) | cmder.app | `bin/cmder/1.3.25/Cmder.exe` |

Basta descompactar o zip dentro da pasta da versão (no Node, o conteúdo da
pasta `node-v14.21.3-win-x64`, não ela inteira). No PHP, copie
`php.ini-development` para `php.ini` e ative `extension_dir = "ext"` e as
extensões que o Laravel usa (`openssl`, `mbstring`, `pdo_mysql`, `fileinfo`,
`curl`, `zip`).

Na primeira vez que o MySQL sobe, o Ninho cria o banco com usuário `root`
**sem senha**, escutando só em `127.0.0.1`.

## Configuração

`ninho.toml` (criado na primeira execução; todo campo é opcional):

```toml
tld = "test"              # loja → loja.test
manage_hosts = true       # escrever no arquivo hosts

[web]
server = "nginx"          # ou "apache"
http_port = 80
# version = "1.27"        # sem isso, usa a mais nova instalada

[php]
# default_version = "8.3"
fastcgi_base_port = 9100   # cada versão instalada reserva `workers` portas a partir daqui
workers = 4               # php-cgi por versão; requisições simultâneas ao mesmo PHP

[mysql]
enabled = true
port = 3306

[mailpit]
enabled = true
smtp_port = 1025          # aponte o MAIL_PORT do Laravel para cá
ui_port = 8025
```

`.ninho.toml` dentro de um projeto (opcional):

```toml
php = "7.4"               # versão de PHP só deste projeto
node = "14"               # versão do Node no terminal do projeto
port = 9090               # também abre em http://localhost:9090
docroot = "htdocs"        # padrão: public/ se existir, senão a raiz
domain = "antigo.test"
```

## Limitações conhecidas

- **Arquivo hosts no Windows exige administrador.** Sem isso, o Ninho mostra
  um aviso e os domínios `.test` não resolvem. Rode como administrador ou
  desligue `manage_hosts`.
- Cada `php-cgi` atende uma requisição por vez (no Windows ele não cria
  processos filhos), por isso o Ninho sobe `workers` deles por versão e o
  nginx (`least_conn`) ou o Apache (`bybusyness`) manda cada requisição para o
  menos ocupado. Com `workers = 1`, um site que chama a si mesmo via HTTP
  durante uma requisição trava até o timeout do servidor web.
- O `httpd.conf` gerado para o Apache é mínimo (só os módulos necessários).
- MySQL: só o MySQL oficial por enquanto (o MariaDB inicializa de outro jeito).
- Testado de ponta a ponta no Linux com nginx e php-cgi reais. **Ainda não foi
  testado no Windows**: os caminhos e a parada de processos foram escritos para
  ele, mas valem um primeiro teste com cuidado.

## Roadmap

1. Download automático de versões (lista oficial de nginx/PHP/MySQL/Mailpit).
2. HTTPS local com `mkcert` (certificado por projeto).
3. Pedir elevação (UAC) só na hora de gravar o hosts.
4. CLI `ninho` usando o mesmo `ninho-core`.
5. MariaDB, PostgreSQL e Redis.
6. Quick share (túnel público) e terminal com o PATH do Ninho.
7. Node e Python por projeto.
