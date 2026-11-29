# Tsuki — custom UI design (1.1.4)

This document is the source of truth for the 1.1.4 visual redesign. It replaces the
Stitch-derived theme in `app/globals.css`. Stitch is no longer the design source for
this release; the user explicitly requested a fully new, custom direction.

## Intent

The current interface reads as a generic dark dashboard: obsidian surfaces, emerald
and sky accents, glass cards, glow shadows. It is competent but forgettable, and it
does not feel like a catalog for long-form animation. The new direction is a
**local-first, cinematic editorial interface**: quiet ink surfaces, warm paper for
light mode, a single plum accent, strong typographic hierarchy, and poster-led
layouts. The app should feel like a carefully kept film library, not a SaaS panel.

## Goals

- A distinctive identity that reads as intentional and custom, not templated.
- Poster-first discovery with generous negative space and clear hierarchy.
- One accent colour used sparingly for actions, progress and selection.
- Excellent dark mode and a genuinely designed light mode with grain.
- Full keyboard access, reduced-motion support and honest loading/empty/error states.

## Non-goals

- No gradient-as-decoration, no neon glow, no emoji logos.
- No new runtime dependencies; no remote fonts or images at runtime.
- No changes to the Tauri/IPC architecture or to `components/ui/*` (shadcn CLI owns them).
- No new routes: the redesign is a skin over the existing SPA.

## Constraints

- Next.js static export (`output: export`), all data via Rust IPC.
- Tailwind v4 CSS-first tokens in `app/globals.css`; `@theme inline` maps tokens to
  shadcn variables so untouched `components/ui/*` keeps working.
- Must work on Linux WebKitGTK and Windows WebView2.
- Legacy disclaimer remains visible in About.

## Approaches considered

| Approach | Trade-off | Decision |
|---|---|---|
| A — Minimal token refresh (keep Stitch layout, swap colours) | Cheap, but keeps the generic dashboard feel | Rejected |
| B — Full custom system (new tokens, editorial layout, bespoke brand mark) | More work across ~10 components; distinctive and coherent | **Chosen** |
| C — Adopt an external template | Fast, but conflicts with "fully new custom" and shadcn ownership | Rejected |

## Token system (primitive → semantic → component)

Primitive tokens are raw values. Semantic tokens map them to purpose and flip per
theme. Component tokens are used only where a component needs a specific treatment.

### Primitives

```css
--ink-950: #080a0f;  --ink-900: #0b0e14;  --ink-850: #111520;
--ink-800: #171c2a;  --ink-700: #222838;  --ink-600: #343c50;
--paper-050: #fcfbf8; --paper-100: #f6f5f2; --paper-200: #eae7e0;
--paper-300: #d6d1c6;
--plum-300: #c4b5fd; --plum-400: #a78bfa; --plum-500: #7c3aed;
--plum-600: #6d28d9;
--sage-400: #6ee7b7; --amber-400: #fbbf24; --rose-400: #fb7185;
```

### Semantics

| Purpose | Dark (default) | Light |
|---|---|---|
| `background` / `surface-app` | `--ink-900` | `--paper-100` |
| `surface-card` | `--ink-850` | `--paper-050` |
| `surface-raised` | `--ink-800` | white |
| `text-primary` | near-white | `--ink-900` |
| `text-muted` | slate | `--ink-600` |
| `border-subtle` | `--ink-700` | `--paper-300` |
| `accent` | `--plum-400` | `--plum-600` |
| `accent-strong` | `--plum-500` | `--plum-600` |
| `success` / `warning` / `danger` | sage / amber / rose | darker variants |

Component tokens: `--poster-frame`, `--hero-rule`, `--status-ready`,
`--status-queued`, `--status-downloaded`, `--status-failed`.

### Typography

- Display and headings: **Plus Jakarta Sans**, tight tracking (`-0.03em`), 600–700.
- Body and UI: **Geist**, 14 px base, 1.5 leading.
- Numbers, durations, telemetry and paths: **JetBrains Mono**, tabular figures.

### Space, radius, motion

- 8 px grid; inline gaps 8/12/16/24/32, section gaps 40/64.
- Radii: 4 (chips), 10 (buttons/inputs), 18 (cards), 28 (hero/sheet).
- Motion: 180–260 ms ease-out for state changes; 320 ms for sheets. No glow or
  elastic motion. `prefers-reduced-motion` collapses all transitions to 0 ms.

## Component anatomy

- **AppShell / Sidebar** — rail is a quiet ink panel with a 1 px hairline divider.
  Brand mark is a custom moon-disc glyph drawn in CSS (two concentric circles), no
  emoji. Active nav item gets a plum left rule and subtle plum-tinted background.
  Rail collapses to icon-only; width uses CSS vars already present.
- **TopBar** — breadcrumb on the left, search/action cluster on the right, no glass.
- **PosterCard** — fixed 2:3 frame with `aspect-[2/3]`, object-cover, explicit
  `loading="lazy"` and dimensions; hover reveals quick actions with `visibility`
  (not `display`) to avoid layout shift; title truncates with `min-w-0`.
- **HeroSpotlight** — full-width editorial banner with poster on one side, kicker,
  title, synopsis and two actions on the other. A thin plum rule replaces glow.
- **StatusBadge** — flat chip with border and 6 px status dot; no filled gradients.
- **EpisodeRow** — number in mono, title, status, size/date, hover quick actions.
- **ConsoleView** — monospace panel with a copy button; error text is always copyable.
- **PlayerOverlay** — translucent ink scrim, controls in a bottom dock, focus ring plum.
- **WizardShell / dialogs** — sheet-style with `inert` on background, labelled fields,
  explicit `type="button"` on non-submit buttons, focus restored on close.

## Route map

| Route | Treatment |
|---|---|
| `/` | Editorial hero + "Continue watching" rail + poster grid with filter bar |
| `/explore` | Source tabs as underlined tabs; poster grid; search field inline |
| `/library` | Compact list/grid toggle, status tabs, sync card, no glass panels |
| `/series?id=` | Poster-led hero, meta column, episode table with status tabs |
| `/show?source=&id=` | Reuse series hero with source badge |
| `/downloads` | Queue table + telemetry strip + copyable console |
| `/watch` `/stream` | Player surface uses PlayerOverlay; mini-player persists |
| `/settings` | Sectioned form, labelled controls, descriptive text |
| `/about` | About cards + disclaimer verbatim from `DISCLAIMER.md` |

## Accessibility and states

- Every interactive element has a visible focus ring using the accent token.
- Buttons declare `type`; icon-only buttons have `aria-label`.
- Form controls are associated with `<label htmlFor>`.
- Modal overlays set `aria-modal`, trap focus and mark the background `inert`.
- Skeletons for loading, illustrated empty states, and `ErrorPanel` with Copy details.
- `prefers-reduced-motion` disables transforms and transitions.

## Migration steps

1. Replace `app/globals.css` tokens with the primitives/semantics above; keep shadcn
   variables mapped through `@theme inline`.
2. Reskin `AppShell`, `TopBar`, `Sidebar`, `PosterCard`, `HeroSpotlight`, detail heroes,
   `EpisodeRow`, `PosterGrid`.
3. Verify dark and light themes on every route, then run lint/typecheck/build.

## Acceptance criteria

- No raw hex colours in components; only tokens.
- No `glass` or glow-shadow utilities left in use.
- Static export builds, lint/typecheck clean, visual comparison against this document.
