import { useState } from "react"
import { FolderIcon, GlobeIcon, PlusIcon, TerminalIcon } from "lucide-react"
import { toast } from "sonner"

import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Input } from "@/components/ui/input"
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select"
import { Skeleton } from "@/components/ui/skeleton"
import { openPath, openTerminal, openUrl } from "@/hooks/use-ninho"
import { api, KIND_LABEL, type ProjectView, type Snapshot, type Template } from "@/lib/api"

const TEMPLATES: { value: Template; label: string }[] = [
  { value: "blank", label: "Em branco" },
  { value: "laravel", label: "Laravel (Composer)" },
]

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
          <div className="truncate text-xs text-muted-foreground">{p.domain}</div>
        </div>
        <Badge variant="secondary">{KIND_LABEL[p.kind] ?? p.kind}</Badge>
      </div>
      {p.kind !== "static" && <PhpSelect project={p} snapshot={snapshot} busy={busy} run={run} />}
      <NodeSelect project={p} snapshot={snapshot} busy={busy} run={run} />
      <div className="flex gap-2">
        <Button size="sm" onClick={() => openUrl(p.url)}>
          <GlobeIcon /> Abrir site
        </Button>
        <Button size="sm" variant="outline" onClick={() => openPath(p.path)}>
          <FolderIcon /> Pasta
        </Button>
        <Button size="sm" variant="outline" onClick={() => openTerminal(p.name)}>
          <TerminalIcon /> Terminal
        </Button>
      </div>
    </div>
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

function NewProjectForm({ busy, run }: Pick<Props, "busy" | "run">) {
  const [name, setName] = useState("")
  const [template, setTemplate] = useState<Template>("blank")

  async function submit(e: React.FormEvent) {
    e.preventDefault()
    const trimmed = name.trim()
    if (!trimmed) return
    if (template === "laravel") toast.info("Baixando o Laravel… isso pode levar alguns minutos.")
    await run(async () => {
      const errors = await api.createProject(trimmed, template)
      setName("")
      return errors
    }, `Projeto ${trimmed} criado.`)
  }

  return (
    <form onSubmit={submit} className="flex flex-wrap items-center gap-2">
      <Input
        value={name}
        onChange={(e) => setName(e.target.value)}
        placeholder="nome-do-projeto"
        autoComplete="off"
        spellCheck={false}
        required
        className="w-auto min-w-40 flex-1"
      />
      <Select items={TEMPLATES} value={template} onValueChange={(v) => setTemplate(v as Template)}>
        <SelectTrigger className="w-48">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          {TEMPLATES.map((t) => (
            <SelectItem key={t.value} value={t.value}>
              {t.label}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      <Button type="submit" disabled={busy}>
        <PlusIcon /> Criar
      </Button>
    </form>
  )
}
