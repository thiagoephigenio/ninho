// Ponte com o Rust. Toda a lógica fica no ninho-core; aqui só tipamos o
// snapshot e os comandos expostos em src-tauri/src/main.rs.
import { invoke } from "@tauri-apps/api/core"

export type Status =
  | { state: "running" }
  | { state: "stopped" }
  | { state: "missing" }
  | { state: "crashed"; detail: string }

export type ProjectKind = "laravel" | "symfony" | "wordpress" | "php" | "static"
export type Template = "blank" | "laravel"

export interface ServiceView {
  id: string
  label: string
  version: string
  port: number | null
  status: Status
  log: string
  url: string | null
}

export interface ProjectView {
  name: string
  domain: string
  url: string
  path: string
  kind: ProjectKind
  /** Versão em uso, já resolvida (`8.2` vira `8.2.34`). */
  php: string | null
  /** O que o .ninho.toml pede; null segue o padrão. */
  php_wanted: string | null
  /** Node em uso; null se não há nenhum em bin/node/ ou o pedido não existe. */
  node: string | null
  node_wanted: string | null
  /** Porta só deste projeto, além do domínio. */
  port: number | null
  /** `http://localhost:<port>`, quando há porta própria. */
  port_url: string | null
}

export interface Snapshot {
  root: string
  tld: string
  web_server: string
  projects: ProjectView[]
  services: ServiceView[]
  installed: Record<string, string[]>
  /** Versão de PHP de quem não pede nenhuma. */
  php_default: string | null
  /** Node de quem não pede nenhum (o mais novo instalado). */
  node_default: string | null
  warnings: string[]
}

/** Comandos que devolvem uma lista de erros (vazia quando deu tudo certo). */
type Errors = string[]

export const api = {
  snapshot: () => invoke<Snapshot>("snapshot"),
  startAll: () => invoke<Errors>("start_all"),
  stopAll: () => invoke<void>("stop_all"),
  startService: (id: string) => invoke<void>("start_service", { id }),
  stopService: (id: string) => invoke<void>("stop_service", { id }),
  reload: () => invoke<Errors>("reload"),
  createProject: (name: string, template: Template) =>
    invoke<Errors>("create_project", { name, template }),
  cloneProject: (url: string, name: string) => invoke<Errors>("clone_project", { url, name }),
  /** Versão do Git instalado; null se não houver. */
  gitVersion: () => invoke<string | null>("git_version"),
  /** `null` volta o projeto para o PHP padrão. */
  setProjectPhp: (name: string, version: string | null) =>
    invoke<Errors>("set_project_php", { name, version }),
  /** `null` volta o projeto para o Node padrão. */
  setProjectNode: (name: string, version: string | null) =>
    invoke<void>("set_project_node", { name, version }),
  /** `null` tira a porta própria do projeto. */
  setProjectPort: (name: string, port: number | null) =>
    invoke<Errors>("set_project_port", { name, port }),
  /** Terminal na pasta do projeto, com o PHP dele no PATH. */
  openTerminal: (name: string) => invoke<void>("open_terminal", { name }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  openPath: (path: string) => invoke<void>("open_path", { path }),
}

export const KIND_LABEL: Record<ProjectKind, string> = {
  laravel: "Laravel",
  symfony: "Symfony",
  wordpress: "WordPress",
  php: "PHP",
  static: "Estático",
}
