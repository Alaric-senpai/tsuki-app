"use client"

import { useCallback, useEffect, useState } from "react"
import { toast } from "sonner"

import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { cn } from "@/lib/utils"
import {
  addCustomReplacement,
  applyReplacementOption,
  fetchReplacementOptions,
  listReplacementOptions,
  type ReplacementOption,
} from "@/lib/ipc/replacements"

type Props = {
  sourceUrl: string
  title: string
  episodeId: number
  onApplied?: () => void
  open?: boolean
  onOpenChange?: (open: boolean) => void
}

/** Let the user choose a replacement link instead of silently swapping one in. */
export function ReplacementOptionsDialog({ sourceUrl, title, episodeId, onApplied, open: controlledOpen, onOpenChange }: Props) {
  const [uncontrolledOpen, setUncontrolledOpen] = useState(false)
  const open = controlledOpen ?? uncontrolledOpen
  const setOpen = onOpenChange ?? setUncontrolledOpen
  const [options, setOptions] = useState<ReplacementOption[]>([])
  const [loading, setLoading] = useState(false)
  const [customUrl, setCustomUrl] = useState("")
  const [error, setError] = useState<string | null>(null)

  const load = useCallback(async () => {
    setLoading(true)
    setError(null)
    try {
      const found = await fetchReplacementOptions(sourceUrl, title)
      setOptions(found.length > 0 ? found : await listReplacementOptions(sourceUrl))
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause))
    } finally {
      setLoading(false)
    }
  }, [sourceUrl, title])

  useEffect(() => {
    if (!open) return
    const timer = setTimeout(() => { void load() }, 0)
    return () => clearTimeout(timer)
  }, [open, load])

  async function apply(option: ReplacementOption) {
    setLoading(true)
    setError(null)
    try {
      const changed = await applyReplacementOption(option.id)
      if (changed === 0) throw new Error("No episode was updated. Try again.")
      toast.success(`Replacement applied: ${option.title}`)
      setOpen(false)
      onApplied?.()
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause))
    } finally {
      setLoading(false)
    }
  }

  async function addCustom() {
    const url = customUrl.trim()
    if (!url) return
    setLoading(true)
    setError(null)
    try {
      const updated = await addCustomReplacement(sourceUrl, url, `Custom replacement for ${title}`)
      setOptions(updated)
      setCustomUrl("")
      toast.success("Custom replacement added. Select it to apply.")
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause))
    } finally {
      setLoading(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <Button
        type="button"
        size="xs"
        variant="ghost"
        onClick={() => setOpen(true)}
        aria-label={`Replacement options for ${title}`}
      >
        Replace
      </Button>
      <DialogContent className="max-h-[85dvh] overflow-y-auto sm:max-w-lg">
        <DialogHeader>
          <DialogTitle className="font-heading text-headline-sm">Replacement options</DialogTitle>
          <DialogDescription className="text-body-sm text-muted-foreground">
            Pick a link for episode {episodeId}. Nothing changes until you choose one.
          </DialogDescription>
        </DialogHeader>

        {loading && <p className="telemetry text-muted-foreground">Searching other sources…</p>}

        {error && (
          <p role="alert" className="rounded-sm border border-destructive/40 bg-destructive/10 p-3 text-body-sm text-destructive">
            {error}
          </p>
        )}

        {!loading && options.length === 0 && (
          <p className="text-body-sm text-muted-foreground">
            No automatic options were found. Add a custom link below.
          </p>
        )}

        <ul className="flex flex-col gap-2">
          {options.map((option) => (
            <li key={option.id}>
              <button
                type="button"
                onClick={() => void apply(option)}
                disabled={loading}
                className={cn(
                  "flex w-full min-w-0 flex-col items-start gap-1 rounded-sm border border-border/60",
                  "bg-surface-low px-3 py-2 text-left transition-colors duration-150",
                  "hover:bg-surface-high motion-reduce:transition-none",
                )}
              >
                <span className="truncate text-body-sm font-medium text-foreground">{option.title}</span>
                <span className="telemetry w-full truncate text-muted-foreground">{option.url}</span>
                <span className="telemetry text-primary">{option.source}</span>
              </button>
            </li>
          ))}
        </ul>

        <div className="flex min-w-0 flex-col gap-2 border-t border-border/60 pt-3">
          <label htmlFor={`custom-replacement-${episodeId}`} className="telemetry text-muted-foreground">
            Custom replacement link
          </label>
          <input
            id={`custom-replacement-${episodeId}`}
            type="url"
            value={customUrl}
            onChange={(event) => setCustomUrl(event.target.value)}
            placeholder="https://…"
            className="min-w-0 rounded-sm border border-border/60 bg-background px-3 py-2 text-body-sm text-foreground"
          />
        </div>

        <DialogFooter>
          <Button type="button" variant="outline" size="xs" onClick={() => setOpen(false)}>
            Cancel
          </Button>
          <Button type="button" size="xs" onClick={() => void addCustom()} disabled={loading || !customUrl.trim()}>
            Add custom
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
