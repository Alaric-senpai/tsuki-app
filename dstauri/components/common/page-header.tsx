import type { ReactNode } from "react"

import { cn } from "@/lib/utils"

type PageHeaderProps = {
  chapter?: string
  eyebrow?: string
  title: string
  description?: string
  actions?: ReactNode
  className?: string
}

export function PageHeader({
  chapter,
  eyebrow,
  title,
  description,
  actions,
  className,
}: PageHeaderProps) {
  const marker = chapter ?? eyebrow
  return (
    <header className={cn("cinema-head", className)}>
      {marker ? <span className="cinema-chapter">{marker}</span> : null}
      <div className="min-w-0">
        <h1 className="cinema-title">{title}</h1>
        {description ? <p className="cinema-copy">{description}</p> : null}
      </div>
      {actions ? <div className="cinema-actions">{actions}</div> : null}
    </header>
  )
}
