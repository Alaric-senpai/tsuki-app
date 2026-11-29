"use client"

import Link from "next/link"
import { usePathname } from "next/navigation"
import {
  ClapperboardIcon,
  CompassIcon,
  DownloadIcon,
  HomeIcon,
  InfoIcon,
  LibraryIcon,
  Settings2Icon,
} from "lucide-react"

import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
} from "@/components/ui/sidebar"
import { cn } from "@/lib/utils"

const PRIMARY_NAV = [
  { title: "Home", href: "/", icon: HomeIcon, chapter: "01" },
  { title: "Explore", href: "/explore", icon: CompassIcon, chapter: "02" },
  { title: "Library", href: "/library", icon: LibraryIcon, chapter: "03" },
  { title: "Downloads", href: "/downloads", icon: DownloadIcon, chapter: "04" },
  { title: "Settings", href: "/settings", icon: Settings2Icon, chapter: "05" },
] as const

export function TsukiSidebar() {
  const pathname = usePathname()
  const isActive = (href: string) =>
    href === "/" ? pathname === "/" : pathname.startsWith(href)

  return (
    <Sidebar collapsible="offcanvas" className="border-r border-pb-line">
      <SidebarHeader className="px-4 py-5">
        <Link href="/" className="flex items-center gap-3 rounded-sm">
          <span className="flex size-10 shrink-0 items-center justify-center rounded-sm border border-pb-amber bg-pb-ink text-pb-amber">
            <ClapperboardIcon className="size-5" aria-hidden="true" />
          </span>
          <span className="min-w-0">
            <span className="block font-heading text-xl font-semibold leading-none text-pb-bone">
              Tsuki
            </span>
            <span className="mt-1 block text-sm text-pb-bone/60">Projection booth</span>
          </span>
        </Link>
      </SidebarHeader>

      <SidebarContent className="px-2">
        <SidebarGroup className="px-2">
          <SidebarGroupContent>
            <SidebarMenu className="gap-1">
              {PRIMARY_NAV.map((item) => {
                const Icon = item.icon
                return (
                  <SidebarMenuItem key={item.href}>
                    <SidebarMenuButton
                      render={<Link href={item.href} />}
                      isActive={isActive(item.href)}
                    >
                      <Link
                        href={item.href}
                        className="group flex h-11 items-center gap-3 rounded-sm px-3 text-base text-pb-bone/70 transition-colors duration-200 ease-out hover:bg-pb-amber/10 hover:text-pb-bone motion-reduce:transition-none"
                      >
                        <Icon
                          className={cn(
                            "size-4 shrink-0 text-pb-bone/50 group-hover:text-pb-amber",
                            isActive(item.href) && "text-pb-amber",
                          )}
                          aria-hidden="true"
                        />
                        <span className="min-w-0 flex-1 truncate">{item.title}</span>
                        <span className="text-sm text-pb-bone/40">{item.chapter}</span>
                      </Link>
                    </SidebarMenuButton>
                  </SidebarMenuItem>
                )
              })}
            </SidebarMenu>
          </SidebarGroupContent>
        </SidebarGroup>
      </SidebarContent>

      <SidebarFooter className="border-t border-pb-line px-4 py-4">
        <Link
          href="/about"
          className="flex items-center gap-2 rounded-sm px-1 py-2 text-base text-pb-bone/70 transition-colors duration-200 ease-out hover:text-pb-bone motion-reduce:transition-none"
        >
          <InfoIcon className="size-4 text-pb-amber" aria-hidden="true" />
          About this programme
        </Link>
        <p className="px-1 pt-2 text-sm text-pb-bone/45">Version 1.1.4</p>
      </SidebarFooter>
    </Sidebar>
  )
}
