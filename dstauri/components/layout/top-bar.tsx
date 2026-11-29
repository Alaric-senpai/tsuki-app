"use client"

import { FormEvent, useEffect, useRef, useState } from "react"
import { usePathname, useRouter } from "next/navigation"
import { SearchIcon } from "lucide-react"

import { SidebarTrigger } from "@/components/ui/sidebar"

import { WindowControls } from "./window-controls"

const TITLES: Record<string, string> = {
  "/": "Home",
  "/explore": "Explore",
  "/library": "Library",
  "/downloads": "Downloads",
  "/settings": "Settings",
  "/about": "About",
  "/series": "Series",
  "/show": "Source series",
  "/item": "Details",
  "/watch": "Player",
  "/stream": "Player",
}

export function TopBar() {
  const pathname = usePathname()
  const router = useRouter()
  const inputRef = useRef<HTMLInputElement>(null)
  const [query, setQuery] = useState("")

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault()
        inputRef.current?.focus()
      }
    }
    window.addEventListener("keydown", onKeyDown)
    return () => window.removeEventListener("keydown", onKeyDown)
  }, [])

  const title =
    TITLES[pathname] ??
    (pathname.startsWith("/series")
      ? "Series"
      : pathname.startsWith("/show")
        ? "Source series"
        : "Projection booth")

  const searchLibrary = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault()
    const value = query.trim()
    if (!value) return
    router.push(`/library?q=${encodeURIComponent(value)}`)
    inputRef.current?.blur()
  }

  return (
    <header className="sticky top-0 z-20 flex h-(--header-height) shrink-0 items-center gap-3 border-b border-pb-line bg-pb-ink/95 px-4 motion-reduce:transition-none lg:px-6">
      <SidebarTrigger className="-ml-1 text-pb-bone/70 transition-colors duration-200 hover:text-pb-bone motion-reduce:transition-none" />
      <span className="h-4 w-px shrink-0 bg-pb-line" aria-hidden="true" />
      <span className="min-w-0 truncate font-heading text-base text-pb-bone">
        {title}
      </span>

      <form
        onSubmit={searchLibrary}
        className="ml-auto flex h-8 items-center gap-2 rounded-sm border border-pb-line bg-pb-ink/80 px-3 transition-colors duration-200 focus-within:border-pb-amber motion-reduce:transition-none md:flex"
        role="search"
      >
        <label htmlFor="cinema-search" className="sr-only">
          Search library
        </label>
        <SearchIcon className="size-3.5 shrink-0 text-pb-bone/70" aria-hidden="true" />
        <input
          ref={inputRef}
          id="cinema-search"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder="Find a title"
          className="w-28 bg-transparent text-sm text-pb-bone outline-none placeholder:text-pb-bone/50 lg:w-44"
        />
        <kbd className="hidden rounded-sm border border-pb-line px-1.5 py-0.5 font-mono text-[0.65rem] text-pb-bone/70 lg:inline">
          ⌘K
        </kbd>
      </form>

      <span className="hidden text-sm text-pb-bone/70 lg:inline">Booth open</span>
      <WindowControls />
    </header>
  )
}
