"use client"

import type { CSSProperties, ReactNode } from "react"
import { SidebarInset, SidebarProvider } from "@/components/ui/sidebar"

import { TsukiSidebar } from "./sidebar"
import { TopBar } from "./top-bar"

export function AppShell({ children }: { children: ReactNode }) {
  return (
    <SidebarProvider
      style={
        {
          "--sidebar-width": "16rem",
          "--header-height": "3.5rem",
        } as CSSProperties
      }
    >
      <TsukiSidebar />
      <SidebarInset className="min-w-0 bg-pb-ink">
        <TopBar />
        <div className="cinema-root flex min-w-0 flex-1 flex-col">{children}</div>
      </SidebarInset>
    </SidebarProvider>
  )
}
