import * as React from "react"
import { Input as InputPrimitive } from "@base-ui/react/input"
import { cn } from "cn"

function Input({ className, type, ...props }: React.ComponentProps<"input">) {
  return (
    <InputPrimitive
      type={type}
      data-slot="input"
      className={cn(
        "h-9 w-full min-w-0 rounded-md border border-input bg-card px-3 py-1 text-base shadow-xs transition-[border-color,box-shadow] outline-none file:inline-flex file:h-6 file:border-0 file:bg-transparent file:text-sm file:font-medium file:text-foreground placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-muted disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-destructive aria-invalid:ring-3 aria-invalid:ring-destructive/20 md:text-sm",
        className
      )}
      {...props}
    />
  )
}

/** Campo com prefixo e/ou sufixo em mono (`www/` … `.test`, `localhost:`):
 *  o usuário vê o endereço final enquanto digita. */
function InputGroup({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="input-group"
      className={cn(
        "flex h-9 min-w-0 items-stretch overflow-hidden rounded-md border border-input bg-card shadow-xs transition-[border-color,box-shadow] focus-within:border-ring focus-within:ring-3 focus-within:ring-muted has-aria-invalid:border-destructive has-aria-invalid:ring-3 has-aria-invalid:ring-destructive/20 has-disabled:opacity-50",
        "*:data-[slot=input]:h-auto *:data-[slot=input]:rounded-none *:data-[slot=input]:border-0 *:data-[slot=input]:bg-transparent *:data-[slot=input]:px-2.5 *:data-[slot=input]:shadow-none *:data-[slot=input]:ring-0",
        className
      )}
      {...props}
    />
  )
}

function InputAddon({
  className,
  align = "start",
  ...props
}: React.ComponentProps<"span"> & { align?: "start" | "end" }) {
  return (
    <span
      data-slot="input-addon"
      className={cn(
        "flex shrink-0 items-center bg-muted px-2.5 font-mono text-xs text-muted-foreground select-none [&_svg:not([class*='size-'])]:size-3.5",
        align === "start" ? "border-r" : "border-l",
        className
      )}
      {...props}
    />
  )
}

export { Input, InputAddon, InputGroup }
