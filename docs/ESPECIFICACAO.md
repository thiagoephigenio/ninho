# Especificação do MVP

Escrita a partir do comportamento observável de ambientes como o Laragon e
da documentação pública deles, sem usar código ou binários de terceiros
(desenvolvimento *clean room*).

## Objetivo

Um app de bandeja que deixa qualquer pasta em `www/` acessível como
`http://<pasta>.test`, com PHP, banco e captura de e-mail, sem configuração
manual.

## Comportamentos

**Projetos**
- Toda subpasta de `www/` (exceto as que começam com `.`) é um projeto.
- Domínio: nome da pasta em minúsculas, sem acentos, com `-` no lugar de
  caracteres inválidos, mais o TLD (`test`).
- Docroot: `public/` se existir; senão a raiz. Pode ser trocado no `.ninho.toml`.
- Tipo detectado: Laravel (`artisan`), Symfony (`symfony.lock` ou
  `bin/console`), WordPress (`wp-config.php` ou `wp-load.php`), PHP
  (`composer.json` ou `index.php`), senão Estático.
- Projetos estáticos não recebem bloco PHP no vhost.
- `http://localhost` lista as pastas de `www/`.

**PHP**
- Versão padrão: a configurada ou a mais nova instalada.
- Um projeto pode pedir outra versão (`php = "7.4"` casa com `7.4.x`). Se a
  versão não estiver instalada, usa a padrão e mostra aviso.
- Cada versão em uso tem um `php-cgi` em `fastcgi_base_port + índice`.

**Serviços**
- Iniciar tudo: regrava configs e hosts, depois sobe servidor web, PHPs,
  MySQL e Mailpit (os que estiverem instalados).
- Se um processo sai em menos de 400 ms, o erro mostra o fim do log.
- Um serviço que cai depois aparece como "caiu", com o fim do log.
- Parada limpa quando existe (`nginx -s stop`, `httpd -k stop`,
  `mysqladmin shutdown`); senão o processo é encerrado.
- Fechar a janela só esconde; sair pela bandeja derruba tudo.

**Arquivo hosts**
- O Ninho controla só o bloco entre `# >>> ninho` e `# <<< ninho <<<`.
- Grava `127.0.0.1` e `::1` para cada domínio; preserva CRLF.
- Só escreve se algo mudou.

**Criar projeto**
- Em branco: `www/<nome>/public/index.php`.
- Laravel: `composer create-project laravel/laravel <nome>`, com o PHP padrão
  do Ninho na frente do PATH.

## Fora do MVP

Download de binários, HTTPS, Quick share, terminal integrado, MariaDB,
PostgreSQL, Redis, Node/Python por projeto.
