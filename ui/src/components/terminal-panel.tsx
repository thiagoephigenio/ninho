import { Fragment, useEffect, useRef, useState } from "react"
import { ChevronDownIcon, CopyIcon, GitBranchIcon, Loader2Icon, PanelBottomCloseIcon, PlusIcon, TerminalIcon, Trash2Icon, XIcon } from "lucide-react"
import { useTheme } from "next-themes"
import { toast } from "sonner"
import "@xterm/xterm/css/xterm.css"

import { Button } from "@/components/ui/button"
import { Select, SelectContent, SelectGroup, SelectItem, SelectLabel, SelectTrigger } from "@/components/ui/select"
import { Separator } from "@/components/ui/separator"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import type { Snapshot } from "@/lib/api"
import { terminals, THEMES, useTerminals, type Branches, type Tab } from "@/lib/terminals"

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
    return [php && `PHP ${php}`, node && `Node ${node}`].filter((v): v is string => !!v)
  }
  const env = activeTab ? versions(activeTab) : []

  // Escondido em vez de desmontado: os shells continuam rodando.
  return (
    <section
      className={open ? "relative flex shrink-0 flex-col border-t bg-terminal text-terminal-foreground" : "hidden"}
      style={{ height }}
      aria-label="Terminal"
    >
      <div
        className="grid h-1.5 shrink-0 cursor-row-resize place-items-center bg-card before:h-[3px] before:w-8 before:rounded-full before:bg-input hover:before:bg-ring"
        onPointerDown={startResize}
        aria-hidden="true"
      />
      <div className="flex h-11 shrink-0 items-center gap-2 border-b bg-card pr-2 pl-3 text-foreground">
        <div className="flex min-w-32 flex-1 items-center gap-1 overflow-x-auto" role="tablist">
          {tabs.map((t) => (
            <div
              key={t.key}
              role="tab"
              aria-selected={t.key === active}
              title={[t.branch && `⎇ ${t.branch}`, ...versions(t)].filter(Boolean).join(" · ")}
              onClick={() => terminals.select(t.key)}
              onAuxClick={(e) => e.button === 1 && terminals.close(t.key)}
              className={
                "group flex h-[30px] shrink-0 cursor-pointer items-center gap-1.5 rounded-sm border pr-1.5 pl-2.5 text-[13px] font-medium " +
                (t.key === active
                  ? "border-border bg-muted text-foreground"
                  : "border-transparent text-muted-foreground hover:bg-muted hover:text-foreground")
              }
            >
              <TerminalIcon className="size-3.5" />
              <span className={t.exited ? "line-through" : ""}>{label(t)}</span>
              <button
                type="button"
                aria-label={`Fechar ${label(t)}`}
                className="grid size-[18px] place-items-center rounded text-muted-foreground opacity-0 group-hover:opacity-100 group-aria-selected:opacity-100 hover:bg-border hover:text-foreground"
                onClick={(e) => {
                  e.stopPropagation()
                  terminals.close(t.key)
                }}
              >
                <XIcon className="size-3.5" />
              </button>
            </div>
          ))}
          <Action label="Novo terminal" onClick={() => terminals.open(activeTab?.project ?? null)}>
            <PlusIcon />
          </Action>
        </div>

        {activeTab?.branch && (
          <div className="flex min-w-0 shrink items-center">
            <BranchPicker key={activeTab.key} tab={activeTab.key} branch={activeTab.branch} />
            <Action label="Copiar branch" onClick={() => copyBranch(activeTab.branch!)}>
              <CopyIcon className="size-3!" />
            </Action>
          </div>
        )}
        {activeTab?.branch && env.length > 0 && <span className="hidden text-muted-foreground md:inline">·</span>}
        {env.length > 0 && (
          <div
            className="hidden items-center gap-1.5 font-mono text-xs whitespace-nowrap text-muted-foreground md:flex"
            title="Versões usadas por este terminal"
          >
            {env.map((v, i) => (
              <Fragment key={v}>
                {i > 0 && <span>·</span>}
                <b className="font-medium text-foreground">{v}</b>
              </Fragment>
            ))}
          </div>
        )}
        <Separator orientation="vertical" className="h-5! self-center" />

        <Select
          value={null}
          onValueChange={(v) => v && terminals.open(v === ROOT ? null : (v as string))}
        >
          <SelectTrigger
            aria-label="Novo terminal em…"
            title="Novo terminal em…"
            className="size-8 justify-center rounded-sm border-none bg-transparent p-0 shadow-none hover:bg-muted [&>svg:last-child]:hidden"
          >
            <ChevronDownIcon className="size-3.5" />
          </SelectTrigger>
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

      <div className="min-h-0 flex-1 py-3 pl-4" style={{ background: THEMES[mode].background }}>
        {tabs.map((t) => (
          <TerminalView key={t.key} tab={t.key} visible={t.key === active} />
        ))}
      </div>
    </section>
  )
}

/** Branch atual da aba; abrir lista as branches e escolher faz o checkout. */
function BranchPicker({ tab, branch }: { tab: number; branch: string }) {
  const [list, setList] = useState<Branches | null>(null)
  const [busy, setBusy] = useState(false)

  function load(open: boolean) {
    if (!open) return
    terminals
      .branches(tab)
      .then(setList)
      .catch((e) => {
        setList({ local: [], remote: [] })
        toast.error("Não consegui listar as branches", { description: String(e) })
      })
  }

  async function checkout(target: string) {
    if (target === branch) return
    setBusy(true)
    try {
      await terminals.checkout(tab, target)
      toast.success(`Agora em ${target}`)
    } catch (e) {
      toast.error(`Não deu para trocar para ${target}`, { description: String(e), duration: 12000 })
    } finally {
      setBusy(false)
    }
  }

  return (
    <Select value={branch} onValueChange={(v) => v && checkout(v as string)} onOpenChange={load}>
      <SelectTrigger
        aria-label={`Branch ${branch}. Trocar de branch`}
        title={`${branch} · clique para trocar de branch`}
        disabled={busy}
        className="h-7 min-w-0 gap-1.5 rounded-sm border-none bg-transparent px-1.5 font-mono text-xs text-muted-foreground shadow-none hover:bg-muted hover:text-foreground"
      >
        {busy ? <Loader2Icon className="size-3.5 animate-spin" /> : <GitBranchIcon className="size-3.5" />}
        <b className="max-w-20 truncate font-medium text-foreground sm:max-w-32 lg:max-w-48">{branch}</b>
      </SelectTrigger>
      <SelectContent
        alignItemWithTrigger={false}
        align="end"
        className="max-h-80 w-auto max-w-(--available-width) min-w-56 font-mono text-xs"
      >
        {!list && <div className="px-2 py-1.5 text-muted-foreground">Carregando…</div>}
        {list && (
          <SelectGroup>
            <SelectLabel>Locais</SelectLabel>
            {/* A atual entra mesmo em HEAD solto, para o Select ter o item. */}
            {(list.local.includes(branch) ? list.local : [branch, ...list.local]).map((b) => (
              <SelectItem key={b} value={b}>
                {b}
              </SelectItem>
            ))}
          </SelectGroup>
        )}
        {list && list.remote.length > 0 && (
          <SelectGroup>
            <SelectLabel>Remotas</SelectLabel>
            {list.remote.map((b) => (
              <SelectItem key={`r:${b}`} value={b}>
                {b}
              </SelectItem>
            ))}
          </SelectGroup>
        )}
      </SelectContent>
    </Select>
  )
}

function copyBranch(branch: string) {
  navigator.clipboard
    .writeText(branch)
    .then(() => toast.success(`Branch ${branch} copiada`))
    .catch(() => toast.error("Não consegui copiar a branch."))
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
