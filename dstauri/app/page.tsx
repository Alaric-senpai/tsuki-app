"use client"

import Link from "next/link"
import { RadioIcon } from "lucide-react"

import { Button } from "@/components/ui/button"
import { CinemaSection } from "@/components/cinema"
import { HomeLibrary, HomeStats, RecentDownloads } from "@/components/features/home/home-sections"
import { HeroSpotlight } from "@/components/features/home/hero-spotlight"
import { UpdatesSection } from "@/components/features/home/updates-section"
import { useLibraryStats, useRecentEpisodes, useSeries } from "@/hooks/use-library"
import { cn } from "@/lib/utils"

type Source = {
  name: string
  description: string
  status: string
  ready: boolean
}

const SOURCES: Source[] = [
  {
    name: "YouTube",
    description: "Search the full YouTube catalog with your own API key.",
    status: "API key required",
    ready: false,
  },
  {
    name: "AnimeCube",
    description: "Temporarily disconnected while its playback endpoints are re-mapped.",
    status: "Temporarily unavailable",
    ready: false,
  },
  {
    name: "DonghuaStream",
    description: "Trending series and the latest releases, no account needed.",
    status: "Ready",
    ready: true,
  },
]

export default function HomePage() {
  const stats = useLibraryStats()
  const series = useSeries()
  const recent = useRecentEpisodes("downloaded", 8)

  return (
    <div className="space-y-12 py-8">
      <HeroSpotlight recent={recent} series={series} />

      <CinemaSection chapter="01" title="Tonight's programme" copy="Your library, downloads and source updates at a glance.">
        <div className="space-y-10">
          <HomeStats stats={stats} />
          <UpdatesSection />
          <RecentDownloads recent={recent} />
          <HomeLibrary series={series} />
        </div>
      </CinemaSection>

      <CinemaSection
        chapter="02"
        title="Projection sources"
        copy="Pick a catalog to browse. Availability is shown per source."
        actions={
          <Button variant="ghost" nativeButton={false} render={<Link href="/explore" />}>
            Browse sources
          </Button>
        }
      >
        <div className="cinema-grid mt-6">
          {SOURCES.map((source) => (
            <article key={source.name} className="cinema-screen">
              <div className="mb-4 flex items-center gap-3">
                <RadioIcon className="size-4 text-pb-amber" aria-hidden="true" />
                <h3 className="font-heading text-lg text-pb-bone">{source.name}</h3>
              </div>
              <p className="cinema-copy">{source.description}</p>
              <p
                className={cn(
                  "cinema-note mt-4",
                  source.ready ? "text-pb-amber" : "text-pb-bone/60",
                )}
              >
                {source.status}
              </p>
            </article>
          ))}
        </div>
      </CinemaSection>
    </div>
  )
}
