import { useEffect, useRef, useState } from "react"
import { CopyIcon, PanelBottomCloseIcon, PlusIcon, TerminalIcon, Trash2Icon, XIcon } from "lucide-react"
import { useTheme } from "next-themes"
import "@xterm/xterm/css/xterm.css"

import { Button } from "@/components/ui/button"
import { Select, SelectContent, SelectItem, SelectTrigger } from "@/components/ui/select"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import type { Snapshot } from "@/lib/api"
import { terminals, THEMES, useTerminals, type Tab } from "@/lib/terminals"

const ROOT = "\0ninho"
const HEIGHT_KEY = "ninho.terminal.height"
const MIN_HEIGHT = 120

function savedHeight() {
  try {
    return Number(localStorage.getItem(HEIGHT_KEY)) || 300
  } catch {
    return 300
  }
}

/** Painel de terminais embaixo da janela, com abas como no VS Code. */
export function TerminalPanel({ snapshot }: { snapshot: Snapshot | null }) {
  const { tabs, active, open } = useTerminals()
  const { resolvedTheme } = useTheme()
  const mode = resolvedTheme === "light" ? "light" : "dark"
  const [height, setHeight] = useState(savedHeight)
  const activeTab = tabs.find((t) => t.key === active)

  useEffect(() => terminals.setTheme(THEMES[mode]), [mode])

  // Ctrl+` mostra/esconde, de qualquer lugar da janela.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.key === "`") {
        e.preventDefault()
        terminals.toggle()
      }
    }
    window.addEventListener("keydown", onKey)
    return () => window.removeEventListener("keydown", onKey)
  }, [])

  function startResize(e: React.PointerEvent) {
    e.preventDefault()
    const startY = e.clientY
    const startH = height
    let h = startH
    const move = (ev: PointerEvent) => {
      h = Math.min(Math.max(startH + startY - ev.clientY, MIN_HEIGHT), window.innerHeight - 160)
      setHeight(h)
    }
    const up = () => {
      window.removeEventListener("pointermove", move)
      window.removeEventListener("pointerup", up)
      try {
        localStorage.setItem(HEIGHT_KEY, String(h))
      } catch {
        // sem storage, só não lembra a altura
      }
    }
    window.addEventListener("pointermove", move)
    window.addEventListener("pointerup", up)
  }

  function label(tab: Tab) {
    const name = tab.project ?? "Ninho"
    const same = tabs.filter((t) => t.project === tab.project)
    return same.length > 1 ? `${name} (${same.indexOf(tab) + 1})` : name
  }

  function versions(tab: Tab) {
    const p = snapshot?.projects.find((p) => p.name === tab.project)
    const php = tab.project ? p?.php : snapshot?.php_default
    const node = tab.project ? p?.node : snapshot?.node_default
    return [php && `PHP ${php}`, node && `Node ${node}`].filter(Boolean).join(" · ")
  }

  // Escondido em vez de desmontado: os shells continuam rodando.
  return (
    <section
      className={open ? "relative flex shrink-0 flex-col border-t bg-background" : "hidden"}
      style={{ height }}
      aria-label="Terminal"
    >
      <div
        className="absolute inset-x-0 -top-1 z-10 h-2 cursor-row-resize hover:bg-primary/20"
        onPointerDown={startResize}
      />
      <div className="flex items-center gap-1 border-b px-2 py-1">
        <div className="flex min-w-0 flex-1 gap-1 overflow-x-auto" role="tablist">
          {tabs.map((t) => (
            <div
              key={t.key}
              role="tab"
              aria-selected={t.key === active}
              title={versions(t)}
              onClick={() => terminals.select(t.key)}
              onAuxClick={(e) => e.button === 1 && terminals.close(t.key)}
              className={
                "group flex shrink-0 cursor-pointer items-center gap-1.5 rounded-md py-1 pr-1 pl-2 text-xs " +
                (t.key === active ? "bg-muted text-foreground" : "text-muted-foreground hover:bg-muted/60")
              }
            >
              <TerminalIcon className="size-3.5" />
              <span className={t.exited ? "line-through" : ""}>{label(t)}</span>
              <button
                type="button"
                aria-label={`Fechar ${label(t)}`}
                className="rounded p-0.5 opacity-0 group-hover:opacity-100 group-aria-selected:opacity-100 hover:bg-foreground/10"
                onClick={(e) => {
                  e.stopPropagation()
                  terminals.close(t.key)
                }}
              >
                <XIcon className="size-3" />
              </button>
            </div>
          ))}
        </div>

        {activeTab && <span className="hidden truncate text-xs text-muted-foreground md:block">{versions(activeTab)}</span>}

        <Action label="Novo terminal" onClick={() => terminals.open(activeTab?.project ?? null)}>
          <PlusIcon />
        </Action>
        <Select
          value={null}
          onValueChange={(v) => v && terminals.open(v === ROOT ? null : (v as string))}
        >
          <SelectTrigger size="sm" aria-label="Novo terminal em…" className="h-7 border-none px-1 shadow-none" />
          <SelectContent alignItemWithTrigger={false} align="end">
            <SelectItem value={ROOT}>Ninho (raiz)</SelectItem>
            {snapshot?.projects.map((p) => (
              <SelectItem key={p.name} value={p.name}>
                {p.name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Action label="Duplicar" disabled={!activeTab} onClick={() => activeTab && terminals.duplicate(activeTab.key)}>
          <CopyIcon />
        </Action>
        <Action label="Fechar terminal" disabled={!activeTab} onClick={() => activeTab && terminals.close(activeTab.key)}>
          <Trash2Icon />
        </Action>
        <Action label="Esconder painel (Ctrl+`)" onClick={terminals.toggle}>
          <PanelBottomCloseIcon />
        </Action>
      </div>

      <div className="min-h-0 flex-1 py-1 pl-2" style={{ background: THEMES[mode].background }}>
        {tabs.map((t) => (
          <TerminalView key={t.key} tab={t.key} visible={t.key === active} />
        ))}
      </div>
    </section>
  )
}

function TerminalView({ tab, visible }: { tab: number; visible: boolean }) {
  const ref = useRef<HTMLDivElement>(null)

  useEffect(() => {
    const el = ref.current!
    terminals.attach(tab, el)
    // Também dispara ao sair do `hidden`, que é quando dá para medir.
    const ro = new ResizeObserver(() => terminals.fit(tab))
    ro.observe(el)
    return () => ro.disconnect()
  }, [tab])

  useEffect(() => {
    if (visible) terminals.focus(tab)
  }, [tab, visible])

  return <div ref={ref} className={visible ? "size-full" : "hidden"} />
}

function Action({
  label,
  children,
  ...props
}: { label: string } & Omit<React.ComponentProps<typeof Button>, "size" | "variant">) {
  return (
    <Tooltip>
      <TooltipTrigger render={<Button size="icon-sm" variant="ghost" aria-label={label} {...props} />}>
        {children}
      </TooltipTrigger>
      <TooltipContent>{label}</TooltipContent>
    </Tooltip>
  )
}
