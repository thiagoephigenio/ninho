import { useCallback, useEffect, useRef, useState } from "react"
import { toast } from "sonner"

import { api, type Snapshot } from "@/lib/api"

/** Estado do Ninho, relido a cada 3 s para pegar serviços que caíram
 *  sozinhos e pastas novas em www/. */
export function useNinho() {
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null)
  const [busy, setBusy] = useState(false)
  const busyRef = useRef(false)

  const refresh = useCallback(async () => {
    try {
      setSnapshot(await api.snapshot())
    } catch (e) {
      toast.error(String(e))
    }
  }, [])

  /** Roda uma ação por vez; mostra os erros devolvidos ou `success`. */
  const run = useCallback(
    async (fn: () => Promise<unknown>, success?: string) => {
      if (busyRef.current) return
      busyRef.current = true
      setBusy(true)
      try {
        const result = await fn()
        const errors = Array.isArray(result) ? (result as string[]) : []
        if (errors.length) toast.error(errors.join("\n"), { duration: 9000 })
        else if (success) toast.success(success)
      } catch (e) {
        toast.error(String(e), { duration: 9000 })
      } finally {
        busyRef.current = false
        setBusy(false)
        await refresh()
      }
    },
    [refresh],
  )

  useEffect(() => {
    refresh()
    const timer = setInterval(() => {
      if (!busyRef.current) refresh()
    }, 3000)
    return () => clearInterval(timer)
  }, [refresh])

  return { snapshot, busy, run }
}

/** Abre pasta/URL e avisa se o Rust recusar. */
export function openPath(path: string) {
  api.openPath(path).catch((e) => toast.error(String(e)))
}
export function openTerminal(name: string) {
  api.openTerminal(name).catch((e) => toast.error(String(e)))
}
export function openUrl(url: string) {
  api.openUrl(url).catch((e) => toast.error(String(e)))
}
