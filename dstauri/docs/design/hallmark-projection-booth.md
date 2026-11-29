# Hallmark Picks — Projection Booth

**Hallmark · v2.0.0**

- **Idea** · A private cinema projection booth: the donghua library is a nightly programme, not a grid of cards. Every screen is a screening; every episode is a scheduling row; the collection is a reel you browse.
- **Look** · Custom, cinematic and tactile. Charcoal booth surfaces, warm bone paper for type, one amber projection signal, restrained plum for rare accents. Flat surfaces, hairline rules, film-perforation rails. No decorative gradients, no glass, no glow.
- **Type** · Plus Jakarta Sans for display and chapter titles; Geist for body and controls; JetBrains Mono only for real telemetry (times, IDs, counts).
- **Chrome** · Sidebar becomes the projector rack (numbered chapters, a live reel indicator). Top bar becomes the marquee header (route title, search, projection status). No borrowed app-chrome look.
- **Hero** · Stage marquee: poster on the left, chapter number and one-line synopsis on the right, one primary action. Headline, sentence and action visible at 1280×800.
- **Signature** · The screening strip: a horizontal film rail of poster frames with chapter markers, so the library reads as a programme rather than a catalogue.
- **Sections** · Marquee (hero) · Now screening (active downloads) · Programme (library/explore) · Screening notes (series detail) · Projection log (console) · Credentials (settings/about).
- **Material** · Real: the user's library, posters, episode numbers, download states and telemetry. Pictures: bundled placeholder posters only as slots. Absent: invented quotes, metrics, logos, testimonials.
- **Sweep** · Hallmark stamp in `globals.css`, `cinema.css` token layer, `sloplint --render` after each page, gates §1–6, finish review, then all build gates.

## Decisions made without asking

- Custom run: no dealt theme. The user asked for a fully new custom feel, so the idea above replaces theme/shape files.
- Two type families; the third (mono) is a telemetry role only, as allowed by craft.
- Existing data hooks and IPC wiring stay untouched; only presentational structure and styling change.
- Streamplay and replacements are explicitly out of scope for this pass.
