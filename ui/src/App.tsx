import {
  FolderOpenIcon,
  MoonIcon,
  PlayIcon,
  RefreshCwIcon,
  SquareIcon,
  SquareTerminalIcon,
  SunIcon,
  TriangleAlertIcon,
} from "lucide-react"
import { useTheme } from "next-themes"

import { ProjectsCard } from "@/components/projects-card"
import { ServicesCard } from "@/components/services-card"
import { TerminalPanel } from "@/components/terminal-panel"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { openPath, useNinho } from "@/hooks/use-ninho"
import { api } from "@/lib/api"
import { terminals } from "@/lib/terminals"

export default function App() {
  const { snapshot, busy, run } = useNinho()
  const running = snapshot?.services.filter((s) => s.status.state === "running").length ?? 0
  const total = snapshot?.services.length ?? 0

  return (
    <div className="flex h-svh flex-col bg-muted/30">
      <header className="shrink-0 border-b bg-background">
        <div className="flex items-center gap-3 px-6 py-3">
          <img src="/icon.png" alt="" className="size-8" />
          <div className="min-w-0 flex-1">
            <div className="font-heading text-base leading-tight font-semibold">Ninho</div>
            <div className="truncate text-xs text-muted-foreground">
              {snapshot ? `${running} de ${total} serviços rodando · ${snapshot.root}` : "carregando…"}
            </div>
          </div>

          <Tooltip>
            <TooltipTrigger
              render={
                <Button variant="ghost" size="icon" disabled={!snapshot} onClick={() => snapshot && openPath(snapshot.root)} />
              }
            >
              <FolderOpenIcon />
            </TooltipTrigger>
            <TooltipContent>Abrir pasta do Ninho</TooltipContent>
          </Tooltip>
          <Tooltip>
            <TooltipTrigger render={<Button variant="ghost" size="icon" onClick={terminals.toggle} />}>
              <SquareTerminalIcon />
            </TooltipTrigger>
            <TooltipContent>Terminal (Ctrl+`)</TooltipContent>
          </Tooltip>
          <ThemeToggle />

          <Tooltip>
            <TooltipTrigger
              render={
                <Button
                  variant="outline"
                  disabled={busy}
                  onClick={() => run(api.reload, "Configurações regravadas.")}
                />
              }
            >
              <RefreshCwIcon /> Recarregar
            </TooltipTrigger>
            <TooltipContent>Relê www/ e ninho.toml e regrava as configurações</TooltipContent>
          </Tooltip>
          <Button variant="outline" disabled={busy} onClick={() => run(api.stopAll, "Serviços parados.")}>
            <SquareIcon /> Parar tudo
          </Button>
          <Button disabled={busy} onClick={() => run(api.startAll, "Serviços iniciados.")}>
            <PlayIcon /> Iniciar tudo
          </Button>
        </div>
      </header>

      <main className="flex min-h-0 flex-1 flex-col gap-4 overflow-auto p-6">
        {snapshot?.warnings.map((w) => (
          <Alert key={w} className="border-amber-500/40 text-amber-700 dark:text-amber-400">
            <TriangleAlertIcon />
            <AlertTitle>Atenção</AlertTitle>
            <AlertDescription>{w}</AlertDescription>
          </Alert>
        ))}

        <div className="grid items-start gap-4 md:grid-cols-[minmax(280px,340px)_1fr]">
          <ServicesCard snapshot={snapshot} busy={busy} run={run} />
          <ProjectsCard snapshot={snapshot} busy={busy} run={run} />
        </div>
      </main>

      <TerminalPanel snapshot={snapshot} />
    </div>
  )
}

function ThemeToggle() {
  const { resolvedTheme, setTheme } = useTheme()
  const dark = resolvedTheme === "dark"
  return (
    <Tooltip>
      <TooltipTrigger render={<Button variant="ghost" size="icon" onClick={() => setTheme(dark ? "light" : "dark")} />}>
        {dark ? <SunIcon /> : <MoonIcon />}
      </TooltipTrigger>
      <TooltipContent>{dark ? "Tema claro" : "Tema escuro"}</TooltipContent>
    </Tooltip>
  )
}
