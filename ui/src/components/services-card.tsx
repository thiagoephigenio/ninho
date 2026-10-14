import { ExternalLinkIcon, FolderIcon, PlayIcon, SquareIcon } from "lucide-react"

import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Skeleton } from "@/components/ui/skeleton"
import { openPath, openUrl } from "@/hooks/use-ninho"
import { api, type ServiceView, type Snapshot } from "@/lib/api"
import { cn } from "@/lib/utils"

type State = ServiceView["status"]["state"]

const DOT: Record<State, string> = {
  running: "bg-emerald-500 ring-3 ring-emerald-500/20",
  stopped: "bg-muted-foreground/40",
  missing: "bg-amber-500",
  crashed: "bg-destructive",
}

const STATE_LABEL: Record<State, string> = {
  running: "rodando",
  stopped: "parado",
  missing: "não instalado",
  crashed: "caiu",
}

interface Props {
  snapshot: Snapshot | null
  busy: boolean
  run: (fn: () => Promise<unknown>, success?: string) => Promise<void>
}

export function ServicesCard({ snapshot, busy, run }: Props) {
  return (
    <Card className="h-fit">
      <CardHeader>
        <CardTitle>Serviços</CardTitle>
        <CardDescription>
          Binários em <code className="font-mono text-xs">bin/&lt;ferramenta&gt;/&lt;versão&gt;</code>
        </CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-1">
        {!snapshot &&
          Array.from({ length: 4 }, (_, i) => <Skeleton key={i} className="h-12 w-full" />)}
        {snapshot?.services.map((s) => (
          <ServiceRow key={s.id} service={s} root={snapshot.root} busy={busy} run={run} />
        ))}
      </CardContent>
    </Card>
  )
}

function ServiceRow({
  service: s,
  root,
  busy,
  run,
}: {
  service: ServiceView
  root: string
  busy: boolean
  run: Props["run"]
}) {
  const state = s.status.state
  const running = state === "running"

  return (
    <div className="rounded-lg px-2 py-2 hover:bg-muted/50">
      <div className="flex items-center gap-3">
        <span className={cn("size-2.5 shrink-0 rounded-full", DOT[state])} title={STATE_LABEL[state]} />
        <div className="min-w-0 flex-1">
          <div className="text-sm font-medium">{s.label}</div>
          <div className="flex items-center gap-1.5 text-xs text-muted-foreground">
            {state === "missing" ? (
              <Badge variant="outline" className="text-amber-600 dark:text-amber-400">
                não instalado
              </Badge>
            ) : (
              <span>{s.version}</span>
            )}
            {s.port != null && <span>· porta {s.port}</span>}
            {running && s.url && (
              <button
                type="button"
                className="inline-flex items-center gap-0.5 text-primary hover:underline"
                onClick={() => openUrl(s.url!)}
              >
                abrir <ExternalLinkIcon className="size-3" />
              </button>
            )}
          </div>
        </div>
        {state === "missing" ? (
          <Button size="sm" variant="outline" onClick={() => openPath(`${root}/bin`)}>
            <FolderIcon /> Pasta bin
          </Button>
        ) : (
          <Button
            size="sm"
            variant={running ? "outline" : "secondary"}
            disabled={busy}
            onClick={() => run(() => (running ? api.stopService(s.id) : api.startService(s.id)))}
          >
            {running ? <SquareIcon /> : <PlayIcon />}
            {running ? "Parar" : "Iniciar"}
          </Button>
        )}
      </div>
      {s.status.state === "crashed" && (
        <pre className="mt-2 max-h-28 overflow-auto rounded-md bg-destructive/10 p-2 text-xs whitespace-pre-wrap text-destructive">
          {s.status.detail}
        </pre>
      )}
    </div>
  )
}
