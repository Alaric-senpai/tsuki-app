"use client"

import Link from "next/link"
import { Link2Icon, PlayIcon } from "lucide-react"

import { Button } from "@/components/ui/button"
import { CinemaProgram } from "@/components/cinema"
import { ReplacementOptionsDialog } from "./replacement-options-dialog"

export interface EpisodeRowData {
  id: number
  seriesId?: number
  seriesName?: string
  videoId: string
  url?: string
  episodeNumber: number | null
  title: string
  status: string
  downloadedAt: string | null
  createdAt: string
}

export const STATUS_TONES: Record<string, "active" | "buffering" | "idle" | "error"> = {
  downloaded: "active",
  queued: "buffering",
  pending: "idle",
  not_started: "idle",
  failed: "error",
}

export function statusTone(status: string): "active" | "buffering" | "idle" | "error" | "stalled" {
  return STATUS_TONES[status] ?? "stalled"
}

export function episodeLabel(episode: EpisodeRowData): string {
  const number = episode.episodeNumber
  return number == null ? episode.title : `Episode ${number}: ${episode.title}`
}

function formatDate(value: string | null): string {
  if (!value) return "Not saved"
  const parsed = Date.parse(value)
  if (Number.isNaN(parsed)) return "Not saved"
  return new Date(parsed).toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    year: "numeric",
  })
}

function programTone(status: string): "active" | "queued" | "muted" {
  if (status === "downloaded") return "active"
  if (status === "queued" || status === "pending") return "queued"
  return "muted"
}

export function EpisodeRow({ episode }: { episode: EpisodeRowData }) {
  return (
    <CinemaProgram
      number={episode.episodeNumber == null ? "--" : String(episode.episodeNumber).padStart(2, "0")}
      title={episode.title}
      tone={programTone(episode.status)}
      meta={
        <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-sm text-pb-bone/70">
          {episode.seriesName ? <span>{episode.seriesName}</span> : null}
          <span className="font-mono text-xs">{episode.videoId}</span>
          <span>{formatDate(episode.downloadedAt ?? episode.createdAt)}</span>
          <span>{episode.status}</span>
        </div>
      }
      actions={
        <>
          {episode.url ? (
            <ReplacementOptionsDialog
              sourceUrl={episode.url}
              title={episode.title}
              episodeId={episode.id}
            />
          ) : null}
          <Button
            size="xs"
            variant="ghost"
            nativeButton={false}
            render={<Link href={`/watch?episodeId=${episode.id}`} />}
            aria-label={`Open ${episodeLabel(episode)} in player`}
          >
            <PlayIcon className="size-3.5" aria-hidden="true" />
            Play
          </Button>
          {episode.url ? (
            <Link2Icon className="sr-only" aria-hidden="true" />
          ) : null}
        </>
      }
    />
  )
}
