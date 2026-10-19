import { useState } from "react"
import {
  ExternalLinkIcon,
  FolderIcon,
  GitBranchIcon,
  GlobeIcon,
  PlusIcon,
  TerminalIcon,
  TriangleAlertIcon,
} from "lucide-react"
import { toast } from "sonner"

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Input } from "@/components/ui/input"
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select"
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

const GIT_DOWNLOAD = "https://git-scm.com/downloads"

interface Props {
  snapshot: Snapshot | null
  busy: boolean
  run: (fn: () => Promise<unknown>, success?: string) => Promise<void>
}

export function ProjectsCard({ snapshot, busy, run }: Props) {
  return (
    <Card>
      <CardHeader>
        <CardTitle>Projetos</CardTitle>
        <CardDescription>
          Cada pasta em <code className="font-mono text-xs">www/</code> vira{" "}
          <code className="font-mono text-xs">http://&lt;pasta&gt;.{snapshot?.tld ?? "test"}</code>
        </CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-4">
        <NewProjectForm busy={busy} run={run} />
        {!snapshot ? (
          <div className="grid gap-3 sm:grid-cols-2">
            <Skeleton className="h-28" />
            <Skeleton className="h-28" />
          </div>
        ) : snapshot.projects.length === 0 ? (
          <div className="rounded-lg border border-dashed p-10 text-center text-sm text-muted-foreground">
            Nenhum projeto ainda.
            <br />
            Crie um acima ou coloque uma pasta em <code className="font-mono">www/</code>.
          </div>
        ) : (
          <div className="grid gap-3 sm:grid-cols-2">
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
    <div className="flex flex-col gap-3 rounded-lg border p-4 transition-colors hover:bg-muted/40">
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <div className="truncate font-medium">{p.name}</div>
          <div className="truncate text-xs text-muted-foreground">
            {p.domain}
            {p.port_url && (
              <>
                {" · "}
                <button
                  type="button"
                  className="underline-offset-2 hover:text-foreground hover:underline"
                  onClick={() => openUrl(p.port_url!)}
                >
                  localhost:{p.port}
                </button>
              </>
            )}
          </div>
        </div>
        <Badge variant="secondary">{KIND_LABEL[p.kind] ?? p.kind}</Badge>
      </div>
      {p.kind !== "static" && <PhpSelect project={p} snapshot={snapshot} busy={busy} run={run} />}
      <NodeSelect project={p} snapshot={snapshot} busy={busy} run={run} />
      {/* `key` zera o campo quando a porta muda por fora (ex.: .ninho.toml). */}
      <PortField key={p.port ?? ""} project={p} busy={busy} run={run} />
      <div className="flex gap-2">
        <Button size="sm" onClick={() => openUrl(p.url)}>
          <GlobeIcon /> Abrir site
        </Button>
        <Button size="sm" variant="outline" onClick={() => openPath(p.path)}>
          <FolderIcon /> Pasta
        </Button>
        <Button size="sm" variant="outline" onClick={() => terminals.open(p.name)}>
          <TerminalIcon /> Terminal
        </Button>
        <Tooltip>
          <TooltipTrigger
            render={<Button size="icon-sm" variant="ghost" aria-label="Terminal externo" onClick={() => openTerminal(p.name)} />}
          >
            <ExternalLinkIcon />
          </TooltipTrigger>
          <TooltipContent>Abrir o terminal numa janela separada</TooltipContent>
        </Tooltip>
      </div>
    </div>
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

  function submit(e: React.FormEvent) {
    e.preventDefault()
    if (!dirty || !valid) return
    const msg = port ? `${p.name} agora também abre em localhost:${port}.` : `${p.name} sem porta própria.`
    run(() => api.setProjectPort(p.name, port), msg)
  }

  return (
    <form onSubmit={submit} className="flex items-center gap-2">
      <Input
        value={value}
        onChange={(e) => setValue(e.target.value)}
        inputMode="numeric"
        placeholder="Porta própria (ex.: 9090)"
        aria-label={`Porta própria de ${p.name}`}
        aria-invalid={!valid}
        autoComplete="off"
        className="h-8 flex-1"
      />
      {dirty && (
        <Button type="submit" size="sm" variant="outline" disabled={busy || !valid}>
          Salvar
        </Button>
      )}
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

  const items = [
    { value: DEFAULT, label: `Padrão (${label} ${fallback ?? "?"})` },
    ...installed.map((v) => ({ value: v, label: `${label} ${v}` })),
  ]
  // .ninho.toml escrito à mão com prefixo ("8.2") ou versão que não existe.
  if (wanted && !installed.includes(wanted)) {
    const resolves = installed.some((v) => v.startsWith(`${wanted}.`))
    items.splice(1, 0, {
      value: wanted,
      label: resolves ? `${label} ${wanted} (${resolved})` : `${label} ${wanted} (não instalado)`,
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
    <Select items={items} value={value} onValueChange={change} disabled={busy}>
      <SelectTrigger size="sm" className="w-full" aria-label={`Versão do ${label} de ${project}`}>
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        {items.map((i) => (
          <SelectItem key={i.value} value={i.value}>
            {i.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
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

/** Git encontrado: versão; `null`: não instalado; `undefined`: ainda não sei. */
type GitState = string | null | undefined

function NewProjectForm({ busy, run }: Pick<Props, "busy" | "run">) {
  const [name, setName] = useState("")
  const [mode, setMode] = useState<Mode>("blank")
  const [url, setUrl] = useState("")
  // Enquanto a pessoa não mexe no nome, ele acompanha a URL.
  const [nameTouched, setNameTouched] = useState(false)
  const [git, setGit] = useState<GitState>(undefined)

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
      toast.info(`Clonando ${trimmed}… repositórios grandes podem levar alguns minutos.`)
      await run(async () => {
        const errors = await api.cloneProject(url.trim(), trimmed)
        setName("")
        setUrl("")
        setNameTouched(false)
        return errors
      }, `Projeto ${trimmed} clonado. Ajuste PHP, Node e porta no card dele.`)
      return
    }
    if (mode === "laravel") toast.info("Baixando o Laravel… isso pode levar alguns minutos.")
    await run(async () => {
      const errors = await api.createProject(trimmed, mode)
      setName("")
      return errors
    }, `Projeto ${trimmed} criado.`)
  }

  const cloning = mode === "git"
  return (
    <form onSubmit={submit} className="flex flex-col gap-2">
      {cloning && <GitStatus git={git} recheck={checkGit} />}
      <div className="flex flex-wrap items-center gap-2">
        {cloning && (
          <Input
            value={url}
            onChange={(e) => changeUrl(e.target.value)}
            placeholder="https://github.com/usuario/projeto.git"
            aria-label="Endereço do repositório"
            autoComplete="off"
            spellCheck={false}
            required
            className="w-auto min-w-64 flex-[2]"
          />
        )}
        <Input
          value={name}
          onChange={(e) => {
            setName(e.target.value)
            setNameTouched(true)
          }}
          placeholder="nome-do-projeto"
          aria-label="Nome da pasta do projeto"
          autoComplete="off"
          spellCheck={false}
          required
          className="w-auto min-w-40 flex-1"
        />
        <Select items={MODES} value={mode} onValueChange={(v) => changeMode(v as Mode)}>
          <SelectTrigger className="w-48">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {MODES.map((t) => (
              <SelectItem key={t.value} value={t.value}>
                {t.label}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Button type="submit" disabled={busy || (cloning && !git)}>
          {cloning ? <GitBranchIcon /> : <PlusIcon />} {cloning ? "Clonar" : "Criar"}
        </Button>
      </div>
    </form>
  )
}

function GitStatus({ git, recheck }: { git: GitState; recheck: () => void }) {
  if (git === undefined) {
    return <p className="text-xs text-muted-foreground">Procurando o Git…</p>
  }
  if (git) {
    return <p className="text-xs text-muted-foreground">Usando o Git {git}. Repositórios privados usam o seu login do Git.</p>
  }
  return (
    <Alert variant="destructive">
      <TriangleAlertIcon />
      <AlertTitle>O Git não está instalado</AlertTitle>
      <AlertDescription>
        <p>Para clonar projetos, instale o Git e clique em "Verificar de novo". Não precisa reabrir o Ninho.</p>
        <div className="mt-2 flex gap-2">
          <Button type="button" size="sm" onClick={() => openUrl(GIT_DOWNLOAD)}>
            Baixar o Git
          </Button>
          <Button type="button" size="sm" variant="outline" onClick={recheck}>
            Verificar de novo
          </Button>
        </div>
      </AlertDescription>
    </Alert>
  )
}
