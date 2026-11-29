"use client"

import Link from "next/link"

import { ErrorPanel } from "@/components/common/data-state"
import {
  CinemaDivider,
  CinemaFilmstrip,
  CinemaMarquee,
  CinemaRailItem,
} from "@/components/cinema"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import type { AsyncResource } from "@/hooks/use-async-resource"
import type { EpisodeWithSeries, SeriesSummary } from "@/lib/ipc/library"

function timestamp(episode: EpisodeWithSeries): number {
  const parsed = Date.parse(episode.downloadedAt ?? episode.createdAt)
  return Number.isNaN(parsed) ? 0 : parsed
}

function SpotlightSkeleton() {
  return (
    <section className="cinema-screen min-h-[22rem]" aria-busy="true">
      <Skeleton className="h-6 w-36" />
      <Skeleton className="mt-6 h-14 w-4/5" />
      <Skeleton className="mt-4 h-4 w-2/3" />
      <Skeleton className="mt-2 h-4 w-1/2" />
      <div className="mt-8 flex gap-3">
        <Skeleton className="h-11 w-32" />
        <Skeleton className="h-11 w-36" />
      </div>
    </section>
  )
}

export function HeroSpotlight({
  recent,
  series,
}: {
  recent: AsyncResource<EpisodeWithSeries[]>
  series: AsyncResource<SeriesSummary[]>
}) {
  if (recent.error) {
    return (
      <ErrorPanel
        title="The screening list could not be loaded"
        error={recent.error}
        onRetry={() => {
          recent.refresh()
          series.refresh()
        }}
      />
    )
  }

  if (recent.loading || series.loading) {
    return <SpotlightSkeleton />
  }

  const episode = [...recent.data].sort((a, b) => timestamp(b) - timestamp(a))[0]
  const match = series.data.find((item) => item.id === episode?.seriesId)
  const fallback = series.data.find((item) => item.bannerUrl) ?? series.data[0]
  const title = episode?.title ?? match?.name ?? fallback?.name ?? "Your archive"
  const description =
    match?.description ??
    fallback?.description ??
    "A private screening room for the series you keep close. Start where you left off, or explore the catalogue."
  const poster = match?.bannerUrl ?? fallback?.bannerUrl ?? "/placeholder-thumbail.jpeg"
  const watchHref = episode ? `/watch?episodeId=${episode.id}` : "/library"
  const detailHref = match ? `/series?id=${match.id}` : "/explore"
  const rail = recent.data.slice(0, 6)

  return (
    <section className="space-y-6" aria-label="Featured screening">
      <CinemaMarquee
        poster={poster}
        title={title}
        copy={description}
        meta={
          <>
            <span className="text-pb-amber">Now showing</span>
            {match && (
              <span className="text-pb-bone/70">
                {match.downloadedEpisodes} of {match.totalEpisodes} episodes saved
              </span>
            )}
            {episode?.episodeNumber && (
              <span className="text-pb-bone/70">Episode {episode.episodeNumber}</span>
            )}
          </>
        }
        actions={
          <>
            <Button
              variant="default"
              nativeButton={false}
              render={<Link href={watchHref} />}
              className="cinema-primary"
            >
              Resume screening
            </Button>
            <Button
              variant="ghost"
              nativeButton={false}
              render={<Link href={detailHref} />}
              className="cinema-secondary"
            >
              Open series
            </Button>
          </>
        }
      />

      {rail.length > 0 && (
        <>
          <CinemaDivider />
          <div className="flex items-end justify-between gap-4">
            <div>
              <p className="text-sm text-pb-bone/70">Recently screened</p>
              <h2 className="font-heading text-xl text-pb-bone">Keep the reel turning</h2>
            </div>
            <Badge variant="outline" className="border-pb-line text-pb-bone/70">
              {rail.length} in rotation
            </Badge>
          </div>
          <CinemaFilmstrip>
            {rail.map((item) => (
              <CinemaRailItem
                key={item.id}
                poster={poster}
                title={item.title}
                meta={`Episode ${item.episodeNumber ?? "—"}`}
              />
            ))}
          </CinemaFilmstrip>
        </>
      )}
    </section>
  )
}
