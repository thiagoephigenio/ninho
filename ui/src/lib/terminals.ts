// Abas de terminal. Cada aba guarda seu xterm e a sessão no Rust fora do
// React: trocar de aba, recolher o painel ou remontar componentes não
// mata o shell nem perde o histórico. Só `close` encerra o processo.
import { useSyncExternalStore } from "react"
import { Channel, invoke } from "@tauri-apps/api/core"
import { Terminal, type ITheme } from "@xterm/xterm"
import { FitAddon } from "@xterm/addon-fit"
import { WebLinksAddon } from "@xterm/addon-web-links"
import { toast } from "sonner"

import { api } from "@/lib/api"

type TermEvent = { kind: "data"; data: string } | { kind: "exit"; code: number }

export interface Tab {
  key: number
  /** null = raiz do Ninho. */
  project: string | null
  exited: boolean
}

interface Session {
  term: Terminal
  fit: FitAddon
  el: HTMLDivElement
  id: Promise<number | null>
}

export const THEMES: Record<"light" | "dark", ITheme> = {
  light: {
    background: "#ffffff",
    foreground: "#1f1f1f",
    cursor: "#1f1f1f",
    selectionBackground: "#add6ff",
    black: "#000000",
    red: "#cd3131",
    green: "#107c10",
    yellow: "#949800",
    blue: "#0451a5",
    magenta: "#bc05bc",
    cyan: "#0598bc",
    white: "#555555",
    brightBlack: "#666666",
    brightRed: "#cd3131",
    brightGreen: "#14ce14",
    brightYellow: "#b5ba00",
    brightBlue: "#0451a5",
    brightMagenta: "#bc05bc",
    brightCyan: "#0598bc",
    brightWhite: "#a5a5a5",
  },
  dark: {
    background: "#0a0a0a",
    foreground: "#cccccc",
    cursor: "#cccccc",
    selectionBackground: "#264f78",
    black: "#000000",
    red: "#cd3131",
    green: "#0dbc79",
    yellow: "#e5e510",
    blue: "#2472c8",
    magenta: "#bc3fbc",
    cyan: "#11a8cd",
    white: "#e5e5e5",
    brightBlack: "#666666",
    brightRed: "#f14c4c",
    brightGreen: "#23d18b",
    brightYellow: "#f5f543",
    brightBlue: "#3b8eea",
    brightMagenta: "#d670d6",
    brightCyan: "#29b8db",
    brightWhite: "#e5e5e5",
  },
}

let tabs: Tab[] = []
let active = null as number | null
let open = false
let nextKey = 1
let theme: ITheme = THEMES.dark
const sessions = new Map<number, Session>()
const listeners = new Set<() => void>()
let state: { tabs: Tab[]; active: number | null; open: boolean } = { tabs, active, open }

function emit() {
  state = { tabs, active, open }
  listeners.forEach((l) => l())
}

function patch(key: number, change: Partial<Tab>) {
  tabs = tabs.map((t) => (t.key === key ? { ...t, ...change } : t))
  emit()
}

export function useTerminals() {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l)
      return () => listeners.delete(l)
    },
    () => state,
  )
}

export const terminals = {
  /** Nova aba no projeto (ou na raiz) e já mostra o painel. */
  open(project: string | null) {
    const key = nextKey++
    tabs = [...tabs, { key, project, exited: false }]
    active = key
    open = true
    emit()
  },
  duplicate(key: number) {
    const tab = tabs.find((t) => t.key === key)
    if (tab) terminals.open(tab.project)
  },
  close(key: number) {
    const i = tabs.findIndex((t) => t.key === key)
    if (i < 0) return
    const s = sessions.get(key)
    if (s) {
      sessions.delete(key)
      s.id.then((id) => id !== null && invoke("term_kill", { id }))
      s.term.dispose()
      s.el.remove()
    }
    tabs = tabs.filter((t) => t.key !== key)
    if (active === key) active = (tabs[i] ?? tabs[i - 1])?.key ?? null
    if (!tabs.length) open = false
    emit()
  },
  select(key: number) {
    active = key
    emit()
    sessions.get(key)?.term.focus()
  },
  /** Mostra/esconde; mostrar sem nenhuma aba abre uma na raiz. */
  toggle() {
    if (!open && !tabs.length) return terminals.open(null)
    open = !open
    emit()
  },
  setTheme(t: ITheme) {
    theme = t
    sessions.forEach((s) => (s.term.options.theme = t))
  },

  /** Põe o xterm da aba dentro de `container`. Na primeira vez cria o
   *  terminal e sobe o shell já com o tamanho certo. */
  attach(key: number, container: HTMLElement) {
    const existing = sessions.get(key)
    if (existing) {
      container.appendChild(existing.el)
      return
    }
    const tab = tabs.find((t) => t.key === key)
    if (!tab) return

    const el = document.createElement("div")
    el.className = "size-full"
    container.appendChild(el)
    const term = new Terminal({
      theme,
      fontFamily: "'Cascadia Mono', Consolas, 'Courier New', monospace",
      fontSize: 13,
      cursorBlink: true,
      scrollback: 5000,
    })
    const fit = new FitAddon()
    term.loadAddon(fit)
    term.loadAddon(new WebLinksAddon((_, url) => api.openUrl(url)))
    term.open(el)
    fit.fit()

    // Ctrl+C copia se houver seleção (senão interrompe); Ctrl+V cola pelo
    // evento de paste do navegador; Ctrl+` sobe para o atalho do painel.
    term.attachCustomKeyEventHandler((e) => {
      if (e.type !== "keydown" || !e.ctrlKey) return true
      if (e.key === "c" && term.hasSelection()) {
        navigator.clipboard.writeText(term.getSelection())
        term.clearSelection()
        return false
      }
      return !(e.key === "v" || e.key === "`")
    })

    const channel = new Channel<TermEvent>()
    channel.onmessage = (ev) => {
      if (ev.kind === "data") return term.write(ev.data)
      // `exit` fecha a aba, como no VS Code; erro deixa a saída à vista.
      if (ev.code === 0) return terminals.close(key)
      term.write(`\r\n\x1b[2m[processo encerrado com código ${ev.code}]\x1b[0m\r\n`)
      patch(key, { exited: true })
    }
    const id = invoke<number>("term_spawn", {
      name: tab.project,
      cols: term.cols,
      rows: term.rows,
      onEvent: channel,
    }).catch((e) => {
      toast.error(String(e))
      term.write(`\x1b[31m${e}\x1b[0m\r\n`)
      patch(key, { exited: true })
      return null
    })
    term.onData((data) => {
      id.then((id) => id !== null && invoke("term_write", { id, data }).catch(() => {}))
    })
    term.onResize(({ cols, rows }) => {
      id.then((id) => id !== null && invoke("term_resize", { id, cols, rows }).catch(() => {}))
    })
    sessions.set(key, { term, fit, el, id })
    term.focus()
  },
  /** Reajusta ao tamanho do container (ignora quando está escondido). */
  fit(key: number) {
    const s = sessions.get(key)
    if (s && s.el.offsetWidth > 0 && s.el.offsetHeight > 0) s.fit.fit()
  },
  focus(key: number) {
    sessions.get(key)?.term.focus()
  },
}
