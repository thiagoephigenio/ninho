import { ArrowUpRightIcon, FolderIcon, PlayIcon, ServerIcon, SquareIcon } from "lucide-react"

import { Tile, type DotState } from "@/components/status"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Skeleton } from "@/components/ui/skeleton"
import { openPath, openUrl } from "@/hooks/use-ninho"
import { api, type ServiceView, type Snapshot } from "@/lib/api"
import { cn } from "@/lib/utils"

type State = ServiceView["status"]["state"]

const DOT: Record<State, DotState> = {
  running: "on",
  stopped: "off",
  missing: "warn",
  crashed: "error",
}

const STATE_LABEL: Record<State, string> = {
  running: "rodando",
  stopped: "parado",
  missing: "não instalado",
  crashed: "caiu",
}

const STATE_COLOR: Record<State, string> = {
  running: "text-success-foreground",
  stopped: "text-muted-foreground",
  missing: "text-brand-strong",
  crashed: "text-destructive",
}

/** `nginx` → `ngx`, `php-8.4` → `php`. */
function monogram(id: string) {
  const known: Record<string, string> = { nginx: "ngx", apache: "apa", mysql: "sql", mailpit: "mp" }
  return known[id] ?? id.split("-")[0].slice(0, 3)
}

interface Props {
  snapshot: Snapshot | null
  busy: boolean
  run: (fn: () => Promise<unknown>, success?: string) => Promise<void>
}

export function ServicesCard({ snapshot, busy, run }: Props) {
  const services = snapshot?.services ?? []
  const running = services.filter((s) => s.status.state === "running").length

  return (
    <Card className="h-fit">
      <CardHeader>
        <CardTitle>
          <ServerIcon /> Serviços
        </CardTitle>
        <CardDescription>
          Binários em <code>bin/&lt;ferramenta&gt;/&lt;versão&gt;</code>
        </CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col">
        {snapshot && services.length > 0 && (
          <>
            <div className="mb-2.5 flex items-center justify-between text-xs text-muted-foreground">
              <span>Ativos</span>
              <b className="font-mono font-semibold text-foreground">
                {running}/{services.length}
              </b>
            </div>
            <div className="mb-4 flex gap-1" aria-label={`${running} de ${services.length} serviços ativos`}>
              {services.map((s) => (
                <span
                  key={s.id}
                  className={cn(
                    "h-1.5 flex-1 rounded-full",
                    s.status.state === "running" ? "bg-success" : "bg-muted shadow-[inset_0_0_0_1px_var(--border)]",
                  )}
                />
              ))}
            </div>
          </>
        )}
        <div className="flex flex-col gap-0.5">
          {!snapshot &&
            Array.from({ length: 4 }, (_, i) => <Skeleton key={i} className="h-14 w-full" />)}
          {snapshot?.services.map((s) => (
            <ServiceRow key={s.id} service={s} root={snapshot.root} busy={busy} run={run} />
          ))}
        </div>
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
    // Padding negativo: o texto fica alinhado ao título do Card.
    <div className="-mx-2.5 rounded-lg p-2.5 transition-colors hover:bg-muted">
      <div className="flex items-center gap-3">
        <Tile state={DOT[state]}>{monogram(s.id)}</Tile>
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2 text-sm leading-5 font-semibold">
            {s.label}
            <span className={cn("font-mono text-[11px] leading-none font-medium tracking-[0.02em]", STATE_COLOR[state])}>
              {STATE_LABEL[state]}
            </span>
          </div>
          <div className="flex items-center gap-1.5 font-mono text-xs leading-4 text-muted-foreground">
            {state !== "missing" && <span>v{s.version}</span>}
            {s.port != null && (
              <>
                {state !== "missing" && <span>·</span>}
                <b className="font-medium text-foreground">:{s.port}</b>
              </>
            )}
            {running && s.url && (
              <button
                type="button"
                className="inline-flex items-center gap-0.5 hover:text-brand-strong"
                onClick={() => openUrl(s.url!)}
              >
                abrir <ArrowUpRightIcon className="size-3" />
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
        <pre className="mt-2 max-h-28 overflow-auto rounded-md bg-destructive/10 p-2 font-mono text-xs whitespace-pre-wrap text-destructive">
          {s.status.detail}
        </pre>
      )}
    </div>
  )
}
