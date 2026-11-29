import Image from "next/image"
import type { ReactNode } from "react"

import { cn } from "@/lib/utils"

type FrameProps = {
  chapter?: string
  title?: string
  copy?: string
  actions?: ReactNode
  children: ReactNode
  className?: string
}

export function CinemaFrame({
  chapter,
  title,
  copy,
  actions,
  children,
  className,
}: FrameProps) {
  return (
    <main className={cn("cinema-root", className)}>
      {(chapter || title || actions) && (
        <header className="cinema-head">
          {chapter && <span className="cinema-chapter">{chapter}</span>}
          <div className="min-w-0">
            {title && <h1 className="cinema-title">{title}</h1>}
            {copy && <p className="cinema-copy">{copy}</p>}
          </div>
          {actions && <div className="cinema-actions">{actions}</div>}
        </header>
      )}
      {children}
    </main>
  )
}

export function CinemaSection({
  chapter,
  title,
  copy,
  actions,
  children,
  className,
}: FrameProps) {
  return (
    <section className={cn("cinema-section", className)}>
      <header className="cinema-head">
        {chapter && <span className="cinema-chapter">{chapter}</span>}
        <div className="min-w-0">
          {title && <h2 className="cinema-title text-2xl">{title}</h2>}
          {copy && <p className="cinema-copy">{copy}</p>}
        </div>
        {actions && <div className="cinema-actions">{actions}</div>}
      </header>
      {children}
    </section>
  )
}

export function CinemaMarquee({
  poster,
  title,
  copy,
  actions,
  meta,
}: {
  poster?: string
  title: string
  copy: string
  actions?: ReactNode
  meta?: ReactNode
}) {
  return (
    <article className="cinema-marquee">
      <div className="cinema-marquee-poster">
        <Image
          src={poster || "/placeholder-thumbail.jpeg"}
          alt=""
          fill
          unoptimized
          priority
          sizes="(max-width: 900px) 100vw, 420px"
          className="object-cover"
        />
      </div>
      <div className="cinema-marquee-body">
        <div className="flex flex-wrap items-center gap-3 text-sm text-pb-bone/70">
          {meta}
        </div>
        <h2 className="cinema-marquee-title">{title}</h2>
        <p className="cinema-copy max-w-2xl text-lg">{copy}</p>
        {actions && <div className="cinema-actions pt-2">{actions}</div>}
      </div>
    </article>
  )
}

export function CinemaFilmstrip({
  children,
  className,
}: {
  children: ReactNode
  className?: string
}) {
  return <div className={cn("cinema-filmstrip", className)}>{children}</div>
}

export function CinemaRailItem({
  poster,
  title,
  meta,
  onClick,
}: {
  poster?: string
  title: string
  meta?: string
  onClick?: () => void
}) {
  const content = (
    <>
      <div className="relative aspect-[2/3] w-full overflow-hidden rounded-sm bg-pb-ink">
        <Image
          src={poster || "/placeholder-thumbail.jpeg"}
          alt=""
          fill
          unoptimized
          sizes="160px"
          className="object-cover"
        />
      </div>
      <p className="cinema-program-title">{title}</p>
      {meta && <p className="cinema-program-meta">{meta}</p>}
    </>
  )
  if (onClick) {
    return (
      <button type="button" onClick={onClick} className="cinema-rail-item text-left disabled:pointer-events-none disabled:opacity-50">
        {content}
      </button>
    )
  }
  return <div className="cinema-rail-item">{content}</div>
}

export function CinemaProgram({
  number,
  title,
  meta,
  actions,
  tone,
}: {
  number: string
  title: string
  meta?: ReactNode
  actions?: ReactNode
  tone?: "active" | "queued" | "muted"
}) {
  return (
    <article className={cn("cinema-program", tone === "active" && "border-pb-amber")}>
      <span className="cinema-program-number">{number}</span>
      <div className="min-w-0 flex-1">
        <p className="cinema-program-title">{title}</p>
        {meta && <div className="cinema-program-meta">{meta}</div>}
      </div>
      {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
    </article>
  )
}

export function CinemaScreen({
  label,
  children,
  className,
}: {
  label?: string
  children: ReactNode
  className?: string
}) {
  return (
    <div className={cn("cinema-screen", className)}>
      {label && <span className="cinema-chapter mb-3 block">{label}</span>}
      {children}
    </div>
  )
}

export function CinemaNote({ children }: { children: ReactNode }) {
  return <p className="cinema-note">{children}</p>
}

export function CinemaDivider() {
  return <div className="cinema-divider" aria-hidden="true" />
}
