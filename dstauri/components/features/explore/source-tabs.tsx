"use client"

import { ChevronDownIcon } from "lucide-react"

import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import type { SourceInfo } from "@/lib/ipc/explore"

/**
 * Per-source switcher for Explore. A dropdown keeps every source reachable
 * without a wide tab strip; unavailable sources are omitted rather than shown
 * as dead controls.
 */
export function SourceTabs({
  sources,
  active,
  onSelect,
}: {
  sources: SourceInfo[]
  active: string
  onSelect: (key: string) => void
}) {
  const available = sources.filter((source) => source.available)
  const current =
    available.find((source) => source.key === active) ?? available[0] ?? null

  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        render={
          <Button variant="outline" size="sm" className="min-w-0 gap-2">
            <span className="telemetry text-muted-foreground">Source</span>
            <span className="min-w-0 truncate text-foreground">
              {current?.label ?? "No sources"}
            </span>
            <ChevronDownIcon className="size-3.5 shrink-0 text-muted-foreground" />
          </Button>
        }
      />
      <DropdownMenuContent align="start">
        {available.map((source) => (
          <DropdownMenuItem
            key={source.key}
            onSelect={() => onSelect(source.key)}
            className={source.key === active ? "bg-surface-high" : undefined}
          >
            {source.label}
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
