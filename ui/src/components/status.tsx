import { cn } from "@/lib/utils"

export type DotState = "on" | "off" | "warn" | "error"

/** Ponto de 8px: cheio com pulso quando rodando, anel vazado quando parado.
 *  A forma muda junto com a cor; o texto do estado vem ao lado. */
export function StatusDot({ state, className }: { state: DotState; className?: string }) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "relative inline-block size-2 shrink-0 rounded-full",
        state === "on" && "bg-success",
        state === "off" && "bg-card shadow-[inset_0_0_0_1.5px_var(--muted-foreground)]",
        state === "warn" && "bg-card shadow-[inset_0_0_0_1.5px_var(--brand-strong)]",
        state === "error" && "bg-destructive",
        className,
      )}
    >
      {state === "on" && (
        <span className="absolute -inset-[3px] animate-ping-soft rounded-full border-2 border-success opacity-0" />
      )}
    </span>
  )
}

/** Quadrado com monograma em mono; o ponto de status vai no canto. */
export function Tile({
  children,
  state,
  className,
}: {
  children: React.ReactNode
  state?: DotState
  className?: string
}) {
  return (
    <div
      className={cn(
        "relative grid size-9 shrink-0 place-items-center rounded-md border bg-muted font-mono text-[11px] leading-none font-semibold tracking-[0.02em] uppercase",
        className,
      )}
    >
      {children}
      {state && <StatusDot state={state} className="absolute -right-[3px] -bottom-[3px] ring-2 ring-card" />}
    </div>
  )
}
