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
  php: string | null
}

export interface Snapshot {
  root: string
  tld: string
  web_server: string
  projects: ProjectView[]
  services: ServiceView[]
  installed: Record<string, string[]>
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
