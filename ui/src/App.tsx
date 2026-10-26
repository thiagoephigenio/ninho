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
import { StatusDot } from "@/components/status"
import { TerminalPanel } from "@/components/terminal-panel"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Separator } from "@/components/ui/separator"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { openPath, useNinho } from "@/hooks/use-ninho"
import { api } from "@/lib/api"
import { terminals, useTerminals } from "@/lib/terminals"

export default function App() {
  const { snapshot, busy, run } = useNinho()
  const { open: terminalOpen } = useTerminals()
  const running = snapshot?.services.filter((s) => s.status.state === "running").length ?? 0
  const total = snapshot?.services.length ?? 0

  return (
    <div className="flex h-svh flex-col bg-background">
      <header className="flex h-16 shrink-0 items-center gap-4 border-b bg-card px-4 lg:px-6">
        <div className="flex shrink-0 items-center gap-3">
          <img src="/icon.png" alt="" className="size-8 rounded-md" />
          <span className="text-lg leading-6 font-semibold tracking-tight">Ninho</span>
        </div>
        <div className="flex min-w-0 items-center gap-2.5">
          {snapshot ? (
            <>
              <Badge variant={running > 0 ? "success" : "secondary"} className="shrink-0 whitespace-nowrap">
                <StatusDot state={running > 0 ? "on" : "off"} />
                {running} de {total} rodando
              </Badge>
              <Badge variant="outline" className="hidden min-w-0 font-mono text-[11px] tracking-[0.02em] md:inline-flex" title={snapshot.root}>
                <span className="truncate">{snapshot.root}</span>
              </Badge>
            </>
          ) : (
            <span className="text-xs text-muted-foreground">carregando…</span>
          )}
        </div>
        <div className="flex-1" />

        <div className="flex shrink-0 items-center gap-2">
          <Tooltip>
            <TooltipTrigger
              render={
                <Button
                  variant="ghost"
                  size="icon"
                  aria-label="Abrir pasta do Ninho"
                  disabled={!snapshot}
                  onClick={() => snapshot && openPath(snapshot.root)}
                />
              }
            >
              <FolderOpenIcon />
            </TooltipTrigger>
            <TooltipContent>Abrir pasta do Ninho</TooltipContent>
          </Tooltip>
          <Tooltip>
            <TooltipTrigger
              render={
                <Button
                  variant="ghost"
                  size="icon"
                  aria-label="Terminal"
                  aria-pressed={terminalOpen}
                  onClick={terminals.toggle}
                />
              }
            >
              <SquareTerminalIcon />
            </TooltipTrigger>
            <TooltipContent>Terminal (Ctrl+`)</TooltipContent>
          </Tooltip>
          <ThemeToggle />
          <Separator orientation="vertical" className="mx-1 h-5! self-center" />

          <Tooltip>
            <TooltipTrigger
              render={
                <Button
                  variant="ghost"
                  aria-label="Recarregar"
                  className="max-lg:px-2.5"
                  disabled={busy}
                  onClick={() => run(api.reload, "Configurações regravadas.")}
                />
              }
            >
              <RefreshCwIcon /> <span className="hidden lg:inline">Recarregar</span>
            </TooltipTrigger>
            <TooltipContent>Relê www/ e ninho.toml e regrava as configurações</TooltipContent>
          </Tooltip>
          <Button
            variant="outline"
            aria-label="Parar tudo"
            title="Parar tudo"
            className="max-lg:px-2.5"
            disabled={busy}
            onClick={() => run(api.stopAll, "Serviços parados.")}
          >
            <SquareIcon /> <span className="hidden lg:inline">Parar tudo</span>
          </Button>
          <Button
            aria-label="Iniciar tudo"
            title="Iniciar tudo"
            className="max-lg:px-2.5"
            disabled={busy}
            onClick={() => run(api.startAll, "Serviços iniciados.")}
          >
            <PlayIcon /> <span className="hidden lg:inline">Iniciar tudo</span>
          </Button>
        </div>
      </header>

      <main className="flex min-h-0 flex-1 flex-col gap-6 overflow-auto bg-dots p-6">
        {snapshot?.warnings.map((w) => (
          <Alert key={w} className="border-brand/40 text-brand-strong">
            <TriangleAlertIcon />
            <AlertTitle>Atenção</AlertTitle>
            <AlertDescription>{w}</AlertDescription>
          </Alert>
        ))}

        <div className="grid items-start gap-6 lg:grid-cols-[372px_1fr]">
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
  const label = dark ? "Tema claro" : "Tema escuro"
  return (
    <Tooltip>
      <TooltipTrigger
        render={<Button variant="ghost" size="icon" aria-label={label} onClick={() => setTheme(dark ? "light" : "dark")} />}
      >
        {dark ? <SunIcon /> : <MoonIcon />}
      </TooltipTrigger>
      <TooltipContent>{label}</TooltipContent>
    </Tooltip>
  )
}
