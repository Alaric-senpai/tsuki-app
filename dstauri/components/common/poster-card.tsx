import Image from "next/image"
import type { ReactNode } from "react"

import { cn } from "@/lib/utils"

type PosterCardProps = {
  title: string
  meta?: string
  imageUrl?: string | null
  badges?: ReactNode
  quickAction?: ReactNode
  className?: string
}

export function PosterCard({
  title,
  meta,
  imageUrl,
  badges,
  quickAction,
  className,
}: PosterCardProps) {
  return (
    <article className={cn("cinema-ticket group relative", className)}>
      <div className="relative aspect-[2/3] w-full overflow-hidden bg-pb-ink">
        <Image
          src={imageUrl || "/placeholder-thumbail.jpeg"}
          alt=""
          fill
          unoptimized
          sizes="(max-width: 700px) 50vw, (max-width: 1200px) 33vw, 20vw"
          className="object-cover transition-transform duration-200 ease-out  motion-reduce:transition-none"
        />
      </div>

      {badges ? (
        <div className="absolute inset-x-0 top-0 flex flex-wrap gap-1.5 p-2">
          {badges}
        </div>
      ) : null}

      <div className="absolute inset-x-0 bottom-0 space-y-1 bg-pb-ink/90 px-3 py-2">
        <p className="cinema-program-title text-pb-bone">{title}</p>
        {meta ? <p className="cinema-program-meta">{meta}</p> : null}
      </div>

      {quickAction ? (
        <div className="absolute right-2 top-2 transition-opacity duration-150 motion-reduce:transition-none">
          {quickAction}
        </div>
      ) : null}
    </article>
  )
}
