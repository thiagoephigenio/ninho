import { useState } from "react"
import { FolderIcon, GlobeIcon, PlusIcon } from "lucide-react"
import { toast } from "sonner"

import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Input } from "@/components/ui/input"
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select"
import { Skeleton } from "@/components/ui/skeleton"
import { openPath, openUrl } from "@/hooks/use-ninho"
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
              <ProjectItem key={p.name} project={p} />
            ))}
          </div>
        )}
      </CardContent>
    </Card>
  )
}

function ProjectItem({ project: p }: { project: ProjectView }) {
  return (
    <div className="flex flex-col gap-3 rounded-lg border p-4 transition-colors hover:bg-muted/40">
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <div className="truncate font-medium">{p.name}</div>
          <div className="truncate text-xs text-muted-foreground">
            {p.domain}
            {p.php && p.kind !== "static" && ` · PHP ${p.php}`}
          </div>
        </div>
        <Badge variant="secondary">{KIND_LABEL[p.kind] ?? p.kind}</Badge>
      </div>
      <div className="flex gap-2">
        <Button size="sm" onClick={() => openUrl(p.url)}>
          <GlobeIcon /> Abrir site
        </Button>
        <Button size="sm" variant="outline" onClick={() => openPath(p.path)}>
          <FolderIcon /> Pasta
        </Button>
      </div>
    </div>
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
