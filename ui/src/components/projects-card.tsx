import { Fragment, useState } from "react"
import {
  ArrowUpRightIcon,
  FileIcon,
  FolderIcon,
  GitBranchIcon,
  GlobeIcon,
  LayersIcon,
  LayoutGridIcon,
  LoaderCircleIcon,
  PlusIcon,
  SquareArrowOutUpRightIcon,
  TerminalIcon,
  TriangleAlertIcon,
} from "lucide-react"
import { toast } from "sonner"

import { Tile } from "@/components/status"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Input, InputAddon, InputGroup } from "@/components/ui/input"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectSeparator,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Skeleton } from "@/components/ui/skeleton"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { openPath, openTerminal, openUrl } from "@/hooks/use-ninho"
import { api, KIND_LABEL, type ProjectView, type Snapshot, type Template } from "@/lib/api"
import { terminals } from "@/lib/terminals"

/** Os modelos do Rust e o clone, que tem formulário próprio. */
type Mode = Template | "git"

const MODES: { value: Mode; label: string }[] = [
  { value: "blank", label: "Em branco" },
  { value: "laravel", label: "Laravel (Composer)" },
  { value: "git", label: "Clonar do Git" },
]

const MODE_ICON: Record<Mode, typeof FileIcon> = {
  blank: FileIcon,
  laravel: LayersIcon,
  git: GitBranchIcon,
}

const GIT_DOWNLOAD = "https://git-scm.com/downloads"

interface Props {
  snapshot: Snapshot | null
  busy: boolean
  run: (fn: () => Promise<unknown>, success?: string) => Promise<void>
}

export function ProjectsCard({ snapshot, busy, run }: Props) {
  const tld = snapshot?.tld ?? "test"
  return (
    <Card>
      <CardHeader>
        <CardTitle>
          <LayoutGridIcon /> Projetos
          {snapshot && (
            <span className="rounded-full border bg-muted px-2 py-[3px] font-mono text-xs leading-none font-medium text-muted-foreground">
              {snapshot.projects.length}
            </span>
          )}
        </CardTitle>
        <CardDescription>
          Cada pasta em <code>www/</code> vira <code>http://&lt;pasta&gt;.{tld}</code>
        </CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-5">
        <NewProjectForm tld={tld} busy={busy} run={run} />
        {!snapshot ? (
          <div className="grid grid-cols-[repeat(auto-fill,minmax(290px,1fr))] gap-4">
            <Skeleton className="h-60 rounded-lg" />
            <Skeleton className="h-60 rounded-lg" />
          </div>
        ) : snapshot.projects.length === 0 ? (
          <div className="rounded-lg border border-dashed p-10 text-center text-sm text-muted-foreground">
            Nenhum projeto ainda.
            <br />
            Crie um acima ou coloque uma pasta em <code className="font-mono">www/</code>.
          </div>
        ) : (
          <div className="grid grid-cols-[repeat(auto-fill,minmax(290px,1fr))] gap-4">
            {snapshot.projects.map((p) => (
              <ProjectItem key={p.name} project={p} snapshot={snapshot} busy={busy} run={run} />
            ))}
          </div>
        )}
      </CardContent>
    </Card>
  )
}

function ProjectItem({
  project: p,
  snapshot,
  busy,
  run,
}: { project: ProjectView; snapshot: Snapshot } & Pick<Props, "busy" | "run">) {
  return (
    <article className="flex flex-col overflow-hidden rounded-lg border bg-card transition-[border-color,box-shadow] hover:border-ring hover:shadow-md">
      <div className="flex items-start gap-3 px-4 pt-4 pb-3.5">
        <Tile>{initials(p.name)}</Tile>
        <div className="min-w-0 flex-1">
          <div className="truncate text-sm leading-5 font-semibold">{p.name}</div>
          <button
            type="button"
            className="inline-flex max-w-full items-center gap-1 font-mono text-xs leading-4 text-muted-foreground hover:text-brand-strong"
            onClick={() => openUrl(p.url)}
          >
            <span className="truncate">{p.domain}</span>
            <ArrowUpRightIcon className="size-3.5 shrink-0" />
          </button>
        </div>
        <Badge variant="brand">{KIND_LABEL[p.kind] ?? p.kind}</Badge>
      </div>
      <div className="grid grid-cols-2 gap-3 px-4 pb-4">
        {p.kind !== "static" && <PhpSelect project={p} snapshot={snapshot} busy={busy} run={run} />}
        <NodeSelect project={p} snapshot={snapshot} busy={busy} run={run} />
        {/* `key` zera o campo quando a porta muda por fora (ex.: .ninho.toml). */}
        <PortField key={p.port ?? ""} project={p} busy={busy} run={run} />
      </div>
      <div className="mt-auto flex items-center gap-2 border-t bg-muted px-4 py-3">
        <Button size="sm" onClick={() => openUrl(p.url)}>
          <GlobeIcon /> Abrir site
        </Button>
        <span className="flex-1" />
        <IconAction label="Abrir pasta" onClick={() => openPath(p.path)}>
          <FolderIcon />
        </IconAction>
        <IconAction label="Abrir terminal" onClick={() => terminals.open(p.name)}>
          <TerminalIcon />
        </IconAction>
        <IconAction label="Abrir o terminal numa janela separada" onClick={() => openTerminal(p.name)}>
          <SquareArrowOutUpRightIcon />
        </IconAction>
      </div>
    </article>
  )
}

function IconAction({ label, children, onClick }: { label: string; children: React.ReactNode; onClick: () => void }) {
  return (
    <Tooltip>
      <TooltipTrigger render={<Button size="icon-sm" variant="outline" aria-label={label} onClick={onClick} />}>
        {children}
      </TooltipTrigger>
      <TooltipContent>{label}</TooltipContent>
    </Tooltip>
  )
}

function FieldLabel({ children, htmlFor }: { children: React.ReactNode; htmlFor?: string }) {
  return (
    <label htmlFor={htmlFor} className="mb-1.5 block text-xs leading-4 font-medium text-muted-foreground">
      {children}
    </label>
  )
}

/** Porta própria do projeto. Vazio tira a porta. */
function PortField({ project: p, busy, run }: { project: ProjectView } & Pick<Props, "busy" | "run">) {
  const saved = p.port?.toString() ?? ""
  const [value, setValue] = useState(saved)
  const trimmed = value.trim()
  const port = trimmed === "" ? null : Number(trimmed)
  const valid = port === null || (Number.isInteger(port) && port >= 1 && port <= 65535)
  const dirty = trimmed !== saved
  const id = `port-${p.name}`

  function submit(e: React.FormEvent) {
    e.preventDefault()
    if (!dirty || !valid) return
    const msg = port ? `${p.name} agora também abre em localhost:${port}.` : `${p.name} sem porta própria.`
    run(() => api.setProjectPort(p.name, port), msg)
  }

  return (
    <form onSubmit={submit} className="col-span-full">
      <FieldLabel htmlFor={id}>Porta</FieldLabel>
      <div className="flex items-center gap-2">
        <InputGroup className="flex-1">
          <InputAddon>localhost:</InputAddon>
          <Input
            id={id}
            value={value}
            onChange={(e) => setValue(e.target.value)}
            inputMode="numeric"
            placeholder="nenhuma"
            aria-label={`Porta própria de ${p.name}`}
            aria-invalid={!valid}
            autoComplete="off"
            className="font-mono text-[13px]!"
          />
          {p.port_url && !dirty && (
            <button
              type="button"
              aria-label={`Abrir localhost:${p.port}`}
              title={`Abrir localhost:${p.port}`}
              className="flex items-center border-l bg-muted px-2.5 text-muted-foreground hover:text-brand-strong"
              onClick={() => openUrl(p.port_url!)}
            >
              <ArrowUpRightIcon className="size-3.5" />
            </button>
          )}
        </InputGroup>
        {dirty && (
          <Button type="submit" variant="outline" disabled={busy || !valid}>
            Salvar
          </Button>
        )}
      </div>
    </form>
  )
}

/** Valor do seletor para "seguir o padrão" (sem a chave no .ninho.toml). */
const DEFAULT = "__default"

type ToolProps = { project: ProjectView; snapshot: Snapshot } & Pick<Props, "busy" | "run">

function PhpSelect({ project: p, snapshot, ...rest }: ToolProps) {
  return (
    <VersionSelect
      {...rest}
      project={p.name}
      label="PHP"
      installed={snapshot.installed.php ?? []}
      fallback={snapshot.php_default}
      wanted={p.php_wanted}
      resolved={p.php}
      save={(v) => api.setProjectPhp(p.name, v)}
    />
  )
}

function NodeSelect({ project: p, snapshot, ...rest }: ToolProps) {
  return (
    <VersionSelect
      {...rest}
      project={p.name}
      label="Node"
      installed={snapshot.installed.node ?? []}
      fallback={snapshot.node_default}
      wanted={p.node_wanted}
      resolved={p.node}
      save={(v) => api.setProjectNode(p.name, v)}
    />
  )
}

function VersionSelect({
  project,
  label,
  installed,
  fallback,
  wanted,
  resolved,
  save,
  busy,
  run,
}: {
  project: string
  label: string
  installed: string[]
  /** Versão de quem segue o padrão. */
  fallback: string | null
  /** O que o .ninho.toml pede. */
  wanted: string | null
  /** Versão em uso, já resolvida. */
  resolved: string | null
  save: (version: string | null) => Promise<unknown>
} & Pick<Props, "busy" | "run">) {
  if (installed.length === 0) return null

  // O rótulo já diz a ferramenta: os itens mostram só a versão.
  const items = [
    { value: DEFAULT, label: `Padrão (${fallback ?? "?"})` },
    ...installed.map((v) => ({ value: v, label: v })),
  ]
  // .ninho.toml escrito à mão com prefixo ("8.2") ou versão que não existe.
  if (wanted && !installed.includes(wanted)) {
    const resolves = installed.some((v) => v.startsWith(`${wanted}.`))
    items.splice(1, 0, {
      value: wanted,
      label: resolves ? `${wanted} (${resolved})` : `${wanted} (não instalado)`,
    })
  }
  const value = wanted ?? DEFAULT

  function change(next: string | null) {
    if (!next || next === value) return
    const version = next === DEFAULT ? null : next
    const name = version ? `${label} ${version}` : `o ${label} padrão (${fallback})`
    run(() => save(version), `${project} agora usa ${name}.`)
  }

  return (
    <div className="min-w-0">
      <FieldLabel>{label}</FieldLabel>
      <Select items={items} value={value} onValueChange={change} disabled={busy}>
        <SelectTrigger className="w-full font-mono text-[13px]" aria-label={`Versão do ${label} de ${project}`}>
          <SelectValue className="truncate" />
        </SelectTrigger>
        <SelectContent>
          {items.map((i) => (
            <SelectItem key={i.value} value={i.value} className="font-mono text-[13px]">
              {i.label}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </div>
  )
}

/** `https://github.com/empresa/Minha Loja.git` → `Minha-Loja`. */
function repoName(url: string) {
  const last = url.trim().replace(/\/+$/, "").split(/[/:]/).pop() ?? ""
  return last
    .replace(/\.git$/, "")
    .replace(/[^A-Za-z0-9_-]+/g, "-")
    .replace(/^-+/, "")
    .slice(0, 63)
}

/** `https://github.com/usuario/loja.git` → `usuario/loja`. */
function repoLabel(url: string) {
  return url.trim().replace(/\.git$/, "").replace(/\/+$/, "").split(/[/:]/).slice(-2).join("/")
}

/** Git encontrado: versão; `null`: não instalado; `undefined`: ainda não sei. */
type GitState = string | null | undefined

function NewProjectForm({ tld, busy, run }: { tld: string } & Pick<Props, "busy" | "run">) {
  const [name, setName] = useState("")
  const [mode, setMode] = useState<Mode>("blank")
  const [url, setUrl] = useState("")
  // Enquanto a pessoa não mexe no nome, ele acompanha a URL.
  const [nameTouched, setNameTouched] = useState(false)
  const [git, setGit] = useState<GitState>(undefined)
  const [cloning, setCloning] = useState<{ repo: string; name: string } | null>(null)

  function checkGit() {
    setGit(undefined)
    api.gitVersion().then(setGit, () => setGit(null))
  }

  function changeMode(next: Mode) {
    setMode(next)
    if (next === "git") checkGit()
  }

  function changeUrl(next: string) {
    setUrl(next)
    if (!nameTouched) setName(repoName(next))
  }

  async function submit(e: React.FormEvent) {
    e.preventDefault()
    const trimmed = name.trim()
    if (!trimmed) return
    if (mode === "git") {
      setCloning({ repo: repoLabel(url), name: trimmed })
      await run(async () => {
        const errors = await api.cloneProject(url.trim(), trimmed)
        setName("")
        setUrl("")
        setNameTouched(false)
        return errors
      }, `Projeto ${trimmed} clonado. Ajuste PHP, Node e porta no card dele.`)
      setCloning(null)
      return
    }
    if (mode === "laravel") toast.info("Baixando o Laravel… isso pode levar alguns minutos.")
    await run(async () => {
      const errors = await api.createProject(trimmed, mode)
      setName("")
      return errors
    }, `Projeto ${trimmed} criado.`)
  }

  if (cloning) {
    return (
      <div className="flex items-center gap-3 rounded-md border bg-muted px-3.5 py-3" role="status">
        <LoaderCircleIcon className="size-4 shrink-0 animate-spin" />
        <div className="min-w-0 flex-1 text-[13px] leading-[18px]">
          Clonando <span className="font-mono text-xs">{cloning.repo}</span> em{" "}
          <span className="font-mono text-xs">www/{cloning.name}</span>
          <span className="text-muted-foreground"> · repositórios grandes podem levar alguns minutos</span>
        </div>
      </div>
    )
  }

  const isGit = mode === "git"
  const ModeIcon = MODE_ICON[mode]
  return (
    <form onSubmit={submit} className="flex flex-col gap-2.5">
      {isGit && <GitStatus git={git} recheck={checkGit} />}
      <div className="flex flex-wrap gap-2">
        {isGit ? (
          <>
            <InputGroup className="min-w-0 flex-[1_1_280px]">
              <InputAddon>
                <GitBranchIcon />
              </InputAddon>
              <Input
                value={url}
                onChange={(e) => changeUrl(e.target.value)}
                placeholder="https://github.com/usuario/projeto.git"
                aria-label="Endereço do repositório"
                autoComplete="off"
                spellCheck={false}
                required
                className="font-mono text-[13px]!"
              />
            </InputGroup>
            <InputGroup className="min-w-40 flex-[0_1_220px]">
              <InputAddon>www/</InputAddon>
              <Input
                value={name}
                onChange={(e) => {
                  setName(e.target.value)
                  setNameTouched(true)
                }}
                placeholder="pasta"
                aria-label="Nome da pasta do projeto"
                autoComplete="off"
                spellCheck={false}
                required
                className="font-mono text-[13px]!"
              />
            </InputGroup>
          </>
        ) : (
          <InputGroup className="min-w-0 flex-[1_1_280px]">
            <InputAddon>www/</InputAddon>
            <Input
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="nome-do-projeto"
              aria-label="Nome da pasta do projeto"
              autoComplete="off"
              spellCheck={false}
              required
              className="font-mono text-[13px]!"
            />
            <InputAddon align="end">.{tld}</InputAddon>
          </InputGroup>
        )}
        <Select items={MODES} value={mode} onValueChange={(v) => changeMode(v as Mode)}>
          <SelectTrigger className="min-w-[170px] flex-[0_1_200px]" aria-label="Modo de criação">
            <ModeIcon className="size-3.5! text-muted-foreground" />
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {MODES.map((t) => {
              const Icon = MODE_ICON[t.value]
              return (
                <Fragment key={t.value}>
                  {t.value === "git" && <SelectSeparator />}
                  <SelectItem value={t.value}>
                    <Icon />
                    {t.label}
                  </SelectItem>
                </Fragment>
              )
            })}
          </SelectContent>
        </Select>
        <Button type="submit" disabled={busy || (isGit && !git)}>
          {isGit ? <GitBranchIcon /> : <PlusIcon />} {isGit ? "Clonar" : "Criar"}
        </Button>
      </div>
    </form>
  )
}

function GitStatus({ git, recheck }: { git: GitState; recheck: () => void }) {
  if (git === undefined) {
    return (
      <p className="flex items-center gap-1.5 text-xs leading-4 text-muted-foreground">
        <LoaderCircleIcon className="size-3.5 animate-spin" /> Procurando o Git…
      </p>
    )
  }
  if (git) {
    return (
      <p className="flex items-center gap-1.5 text-xs leading-4 text-muted-foreground">
        <GitBranchIcon className="size-3.5" />
        <span>
          Usando <b className="font-mono font-medium text-foreground">git {git}</b>. Repositórios privados usam o seu
          login do Git.
        </span>
      </p>
    )
  }
  return (
    <p className="flex flex-wrap items-center gap-x-1.5 gap-y-1 text-xs leading-4 text-destructive">
      <TriangleAlertIcon className="size-3.5" />
      <span>Git não encontrado no PATH. Instale e verifique de novo; não precisa reabrir o Ninho.</span>
      <button type="button" className="font-medium underline underline-offset-2" onClick={() => openUrl(GIT_DOWNLOAD)}>
        Baixar o Git
      </button>
      <span>·</span>
      <button type="button" className="font-medium underline underline-offset-2" onClick={recheck}>
        Verificar de novo
      </button>
    </p>
  )
}

/** `app-antigo` → `aa`, `loja` → `lo`. */
function initials(name: string) {
  const parts = name.split(/[^A-Za-z0-9]+/).filter(Boolean)
  if (parts.length >= 2) return (parts[0][0] + parts[1][0]).toLowerCase()
  return (parts[0] ?? name).slice(0, 2).toLowerCase()
}
