# MiaoBili Design System v3.0 & Full-App Redesign Blueprint

> **Status**: Approved Production Specification (Locked to Studio Visual North-Star Mockups)  
> **Companion Craft Standard**: [MiaoBili Studio UI/UX Craft Skill](./ui-craft-skill.md)  
> **Platform Constraints**: [UI Box-Model & Platform Rules](../ui-guidelines.md)  
> **Target Branch**: `sprint/14-ui-redesign-v3`

---

## 1. Visual North-Star Architecture

MiaoBili v3.0 replaces the flat v1/v2 developer wireframe with a **calm obsidian (Dark) / crisp porcelain (Light) editorial video-client architecture**:

- **95% Quiet Monochrome Architecture**: Cool obsidian dark (`#0E0F12`) and cool porcelain light (`#F6F7F9`) frame colorful Bilibili thumbnails, MV photography, and live streams without visual noise.
- **4-Step Tonal Elevation Ladder**:
  - **Dark Obsidian**: Canvas `#0E0F12` -> Surface-1 `#16171C` (panels, grouped cards, Watch right rail, Live chat, Dynamic cards, Description card) -> Surface-2 `#1F2128` (action pills, rounded composers, active nav/tab pills, inputs, chips) -> Surface-3 `#272932` (popovers, context menus, modals, dropdowns) + specular hairlines `rgba(255, 255, 255, 0.07)`.
  - **Light Porcelain**: Canvas `#F6F7F9` -> Surface-1 `#FFFFFF` (cards, Watch right rail, Settings groups, Live chat with `1px solid rgba(15, 23, 42, 0.07)` + whisper shadow `0 1px 3px rgba(15, 23, 42, 0.04)`) -> Surface-2 `#ECEEF2` (action pills, pill composers, tab tracks, inputs) -> Surface-3 `#FFFFFF` (floating overlays with layered shadow).
- **Zero Blinding Dark-Mode Bricks**: Primary CTAs are **soft capsules (`border-radius: 999px`)** — `#EDEEF0` with `#0E0F12` ink on Dark; `#181A1F` with `#FFFFFF` ink on Light.
- **Whisper Semantic Accents (<= 5% surface area)**:
  - `--accent` (`#FB7299` Dark / `#E04E78` icon & `#BD335D` text Light) **ONLY** on active Like / Coin / Favorite icons & subtle `--accent-soft` pill fills.
  - `--live` (`#FB5A7A` Dark / `#DC3545` Light) **ONLY** on live status dots & compact `LIVE` badges.
  - `--danger` (`#F07A74` Dark / `#C53932` Light) **ONLY** on destructive actions & errors.
- **Concentric Modern Geometry**: `6px` badges -> `10px` inner rows/inputs -> `12px` video covers/player stage/description cards -> `16px` primary panels & grouped Settings cards -> `999px` capsule pills/composers/CTAs/chips.
- **Platform Performance Guarantees**:
  - `box-sizing: border-box !important` exists **ONLY** in `packages/ui/src/styles.css` (`check:ui-rules`).
  - **ZERO `backdrop-filter`** on scrolling surfaces (60fps Android WebView).
  - **PRESERVE** `mediaTransition.ts` shared-element cover fly-back, pinned Watch Page video stage, and `-webkit-tap-highlight-color: transparent`.
  - `--surface` remains a literal 6-digit hex (`#F6F7F9` Light / `#0E0F12` Dark) so `useMobileAppearance.ts` paints native Android/Electron window backgrounds seamlessly.

---

## 2. Token System Specification (`packages/ui/src/tokens.css`)

### 2.1 WCAG AA Contrast Verification Matrix

All readable text pairs pass **WCAG 2.1 AA (>= 4.5:1)** and all UI icons/graphical indicators pass **>= 3.0:1**:

| Pair | Dark Ratio | Light Ratio | Gate |
|---|---|---|---|
| `--ink` on `--bg-canvas` | `17.26:1` (`#F2F3F5` / `#0E0F12`) | `16.90:1` (`#14161A` / `#F6F7F9`) | AAA Pass |
| `--ink` on `--surface-1` | `16.12:1` (`#F2F3F5` / `#16171C`) | `18.11:1` (`#14161A` / `#FFFFFF`) | AAA Pass |
| `--ink` on `--surface-2` | `14.48:1` (`#F2F3F5` / `#1F2128`) | `15.59:1` (`#14161A` / `#ECEEF2`) | AAA Pass |
| `--ink-secondary` on `--surface-2` | `8.10:1` (`#B4B8C2` / `#1F2128`) | `8.02:1` (`#424752` / `#ECEEF2`) | AAA Pass |
| `--muted` on `--bg-canvas` | `6.64:1` (`#9498A3` / `#0E0F12`) | `5.88:1` (`#5B606B` / `#F6F7F9`) | AA Pass |
| `--muted` on `--surface-1` | `6.20:1` (`#9498A3` / `#16171C`) | `6.31:1` (`#5B606B` / `#FFFFFF`) | AA Pass |
| `--muted` on `--surface-2` | `5.57:1` (`#9498A3` / `#1F2128`) | `5.43:1` (`#5B606B` / `#ECEEF2`) | AA Pass |
| `--cta-ink` on `--cta-bg` | `16.51:1` (`#0E0F12` / `#EDEEF0`) | `17.41:1` (`#FFFFFF` / `#181A1F`) | AAA Pass |
| `--accent` icon on `--surface-2` | `6.10:1` (`#FB7299` / `#1F2128`) | `3.53:1` (`#E04E78` / `#ECEEF2`) | Icon AA Pass |
| `--accent-ink` text on `--surface-2` | `6.10:1` (`#FB7299` / `#1F2128`) | `4.76:1` (`#BD335D` / `#ECEEF2`) | Text AA Pass |
| `--danger` on `--surface-2` | `5.93:1` (`#F07A74` / `#1F2128`) | `4.51:1` (`#C53932` / `#ECEEF2`) | Text AA Pass |
| `--live` on `--surface-1` | `5.83:1` (`#FB5A7A` / `#16171C`) | `4.53:1` (`#DC3545` / `#FFFFFF`) | AA Pass |

### 2.2 Copy-Paste-Ready `packages/ui/src/tokens.css`

```css
:root {
  color-scheme: light;

  /* ── Surface Ladder (Light Porcelain) ─────────────────────────────── */
  --bg-canvas: #F6F7F9;
  --surface-1: #FFFFFF;
  --surface-2: #ECEEF2;
  --surface-3: #FFFFFF;
  --surface-hover: #E3E6EC;

  /* ── Borders & Specular Hairlines ─────────────────────────────────── */
  --border-subtle: rgba(15, 23, 42, 0.07);
  --border-strong: rgba(15, 23, 42, 0.14);
  --border-inner: rgba(15, 23, 42, 0.08);

  /* ── Typography Ink Ladder ────────────────────────────────────────── */
  --ink: #14161A;
  --ink-secondary: #424752;
  --muted: #5B606B;
  --ink-tertiary: #676D79;

  /* ── Primary Capsule CTA & Focus ──────────────────────────────────── */
  --cta-bg: #181A1F;
  --cta-hover: #2A2D35;
  --cta-ink: #FFFFFF;
  --focus: #475061;

  /* ── Whisper Semantic Accents (<= 5% UI area) ─────────────────────── */
  --accent: #E04E78;
  --accent-ink: #BD335D;
  --accent-soft: rgba(224, 78, 120, 0.10);
  --accent-border: rgba(224, 78, 120, 0.24);

  --live: #DC3545;
  --live-soft: rgba(220, 53, 69, 0.10);

  --danger: #C53932;
  --danger-soft: rgba(197, 57, 50, 0.09);

  /* ── Shadows & Scrims ─────────────────────────────────────────────── */
  --shadow-sm: 0 1px 3px rgba(15, 23, 42, 0.04), 0 1px 1px rgba(15, 23, 42, 0.02);
  --shadow-md: 0 8px 24px rgba(15, 23, 42, 0.08), 0 2px 6px rgba(15, 23, 42, 0.04);
  --shadow-lg: 0 20px 48px rgba(15, 23, 42, 0.14), 0 4px 12px rgba(15, 23, 42, 0.06);
  --scrim-backdrop: rgba(15, 23, 42, 0.42);
  --media-badge-bg: rgba(14, 15, 18, 0.78);

  /* ── Backward-Compatible v1/v2 Aliases ────────────────────────────── */
  /* Literal 6-digit hex on --surface required by useMobileAppearance.ts */
  --surface: #F6F7F9;
  --soft: var(--surface-2);
  --line: var(--border-subtle);
  --error: var(--danger);

  /* ── Concentric Radii ─────────────────────────────────────────────── */
  --radius-xs: 6px;
  --radius-sm: 10px;
  --radius-md: 12px;
  --radius-lg: 16px;
  --radius-pill: 999px;
  --ui-radius: var(--radius-sm);

  /* ── Strict 4px/8px Spacing Scale ─────────────────────────────────── */
  --space-1: 0.25rem;  /*  4px */
  --space-2: 0.5rem;   /*  8px */
  --space-3: 0.75rem;  /* 12px */
  --space-4: 1rem;     /* 16px */
  --space-5: 1.25rem;  /* 20px */
  --space-6: 1.5rem;   /* 24px */
  --space-8: 2rem;     /* 32px */
  --space-10: 2.5rem;  /* 40px */
  --space-12: 3rem;    /* 48px */

  /* ── CJK-Calibrated Typography Scale ──────────────────────────────── */
  --font-sans: "PingFang SC", "HarmonyOS Sans SC", "Hiragino Sans GB", "Microsoft YaHei", "Noto Sans CJK SC", system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
  --font-mono: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;

  --text-title: 1.25rem;    /* 20px */
  --text-section: 0.9375rem;/* 15px */
  --text-body: 0.875rem;    /* 14px */
  --text-meta: 0.8125rem;   /* 13px */
  --text-micro: 0.75rem;    /* 12px */

  --lh-tight: 1.35;
  --lh-normal: 1.5;
  --lh-relaxed: 1.62;

  /* ── Control Geometry & Motion ────────────────────────────────────── */
  --ui-control-height: 2.25rem; /* 36px desktop default; 44px on coarse/mobile */
  --ui-gap: var(--space-3);
  --motion-duration: 0.16s;
  --motion-easing: cubic-bezier(0.2, 0.8, 0.2, 1);
  --motion-loading-duration: calc(var(--motion-duration) * 6);
}

:root[data-appearance="dark"] {
  color-scheme: dark;

  /* ── Surface Ladder (Dark Obsidian) ───────────────────────────────── */
  --bg-canvas: #0E0F12;
  --surface-1: #16171C;
  --surface-2: #1F2128;
  --surface-3: #272932;
  --surface-hover: #242630;

  /* ── Borders & Specular Hairlines ─────────────────────────────────── */
  --border-subtle: rgba(255, 255, 255, 0.07);
  --border-strong: rgba(255, 255, 255, 0.13);
  --border-inner: rgba(255, 255, 255, 0.08);

  /* ── Typography Ink Ladder ────────────────────────────────────────── */
  --ink: #F2F3F5;
  --ink-secondary: #B4B8C2;
  --muted: #9498A3;
  --ink-tertiary: #878C99;

  /* ── Primary Capsule CTA (Calm Off-White, Zero Glare) ─────────────── */
  --cta-bg: #EDEEF0;
  --cta-hover: #DCDFE4;
  --cta-ink: #0E0F12;
  --focus: #A5ACB8;

  /* ── Whisper Semantic Accents ─────────────────────────────────────── */
  --accent: #FB7299;
  --accent-ink: #FB7299;
  --accent-soft: rgba(251, 114, 153, 0.13);
  --accent-border: rgba(251, 114, 153, 0.28);

  --live: #FB5A7A;
  --live-soft: rgba(251, 90, 122, 0.14);

  --danger: #F07A74;
  --danger-soft: rgba(240, 122, 116, 0.13);

  /* ── Shadows & Scrims ─────────────────────────────────────────────── */
  --shadow-sm: 0 1px 2px rgba(0, 0, 0, 0.28);
  --shadow-md: 0 8px 24px rgba(0, 0, 0, 0.44), 0 1px 2px rgba(0, 0, 0, 0.28);
  --shadow-lg: 0 20px 48px rgba(0, 0, 0, 0.58), 0 2px 6px rgba(0, 0, 0, 0.36);
  --scrim-backdrop: rgba(7, 8, 10, 0.68);
  --media-badge-bg: rgba(14, 15, 18, 0.78);

  /* ── Backward-Compatible Aliases ──────────────────────────────────── */
  --surface: #0E0F12;
  --soft: var(--surface-2);
  --line: var(--border-subtle);
  --error: var(--danger);
}

@media (prefers-color-scheme: dark) {
  :root[data-appearance="system"] {
    color-scheme: dark;
    --bg-canvas: #0E0F12;
    --surface-1: #16171C;
    --surface-2: #1F2128;
    --surface-3: #272932;
    --surface-hover: #242630;
    --border-subtle: rgba(255, 255, 255, 0.07);
    --border-strong: rgba(255, 255, 255, 0.13);
    --border-inner: rgba(255, 255, 255, 0.08);
    --ink: #F2F3F5;
    --ink-secondary: #B4B8C2;
    --muted: #9498A3;
    --ink-tertiary: #878C99;
    --cta-bg: #EDEEF0;
    --cta-hover: #DCDFE4;
    --cta-ink: #0E0F12;
    --focus: #A5ACB8;
    --accent: #FB7299;
    --accent-ink: #FB7299;
    --accent-soft: rgba(251, 114, 153, 0.13);
    --accent-border: rgba(251, 114, 153, 0.28);
    --live: #FB5A7A;
    --live-soft: rgba(251, 90, 122, 0.14);
    --danger: #F07A74;
    --danger-soft: rgba(240, 122, 116, 0.13);
    --shadow-sm: 0 1px 2px rgba(0, 0, 0, 0.28);
    --shadow-md: 0 8px 24px rgba(0, 0, 0, 0.44), 0 1px 2px rgba(0, 0, 0, 0.28);
    --shadow-lg: 0 20px 48px rgba(0, 0, 0, 0.58), 0 2px 6px rgba(0, 0, 0, 0.36);
    --scrim-backdrop: rgba(7, 8, 10, 0.68);
    --media-badge-bg: rgba(14, 15, 18, 0.78);
    --surface: #0E0F12;
    --soft: var(--surface-2);
    --line: var(--border-subtle);
    --error: var(--danger);
  }
}

@media (max-width: 600px), (pointer: coarse) {
  :root {
    --ui-control-height: 2.75rem; /* 44px Apple HIG coarse touch minimum */
  }
}

@media (prefers-reduced-motion: reduce) {
  :root {
    --motion-duration: 0s;
  }
}
```

### 2.3 Plugin Iframe Token Forwarding (`apps/web/src/components/PluginPanel.vue`)
Extend `names` in `PluginPanel.vue` so all Audio DSP plugin iframes automatically inherit v3 surfaces, radii, shadows, and semantic tokens:
```ts
const names = [
  '--bg-canvas', '--surface-1', '--surface-2', '--surface-3', '--surface-hover',
  '--border-subtle', '--border-strong', '--border-inner',
  '--ink', '--ink-secondary', '--muted', '--ink-tertiary',
  '--cta-bg', '--cta-hover', '--cta-ink', '--focus',
  '--accent', '--accent-ink', '--accent-soft', '--accent-border',
  '--danger', '--danger-soft', '--live', '--live-soft',
  '--shadow-sm', '--shadow-md', '--shadow-lg',
  '--radius-xs', '--radius-sm', '--radius-md', '--radius-lg', '--radius-pill',
  '--surface', '--soft', '--line', '--error',
  '--motion-duration', '--motion-easing', '--motion-loading-duration',
  '--ui-radius', '--ui-control-height',
]
```

---

## 3. Shared UI Kit Redesign (`packages/ui/src/styles.css`)

> **CRITICAL RULE**: `packages/ui/src/styles.css` is the **SOLE** file allowed to declare `box-sizing: border-box !important`. Every component and plugin inherits it automatically.

### Design Upgrades Over v2
1. **Buttons**:
   - Default (`.ui-button`): Tactile `Surface-2` rounded pill (`--radius-pill`) with `1px solid var(--border-subtle)`, calm `--ink` text, hover stepping to `--surface-hover`.
   - Primary (`.ui-button.primary`): **Soft capsule CTA** (`border-radius: var(--radius-pill)`, `background: var(--cta-bg)`, `color: var(--cta-ink)`, `border-color: transparent`, `font-weight: 550`, hover `--cta-hover`). Zero blinding dark-mode bricks!
   - Text / Ghost (`.ui-button.text-button`): Clean transparent pill that reveals `--surface-2` on hover.
   - Danger (`.ui-button.danger`): `--danger` text with `--danger-soft` hover/fill.
   - Icon Button (`.ui-icon-button`): Circular (`--radius-pill`) `36px` desktop / `44px` mobile target with `--surface-2` hover.
2. **Inputs (`.ui-field`)**:
   - Rounded tonal surface (`background: var(--surface-2)`, `border: 1px solid var(--border-subtle)`, `border-radius: var(--radius-sm)` — or `.is-pill` for `999px` search/comment/chat bars). Focus elevates border to `var(--border-strong)` with subtle ring — NEVER bare bottom-border lines!
3. **Switches (`m-switch .ui-toggle`)**:
   - Sleek `40px × 22px` pill track (`background: var(--surface-2)`, `1px solid var(--border-strong)`). Checked state transitions to `background: var(--cta-bg)` with crisp `16px` thumb (`var(--cta-ink)` in dark/light, `box-shadow: 0 1px 2px rgba(0,0,0,0.24)`).
4. **Selects (`m-select`)**:
   - `.ui-select-trigger` becomes a clean tonal `Surface-2` pill (`padding: 0 12px`, `border-radius: var(--radius-pill)` or `--radius-sm` inside cards) with refined chevron.
   - `.ui-select-menu` sits on **`Surface-3`** (`border: 1px solid var(--border-strong)`, `border-radius: var(--radius-md)`, `padding: 4px`, `box-shadow: var(--shadow-md)`), with `8px` (`--radius-xs` / `8px`) rounded options.
5. **Segmented Controls (`m-segmented`)**:
   - Track sits on `Surface-2` (`border-radius: var(--radius-pill)` or `10px`, `padding: 3px`, `1px solid var(--border-subtle)`). Active `.ui-segment[aria-pressed=true]` renders on `Surface-1` (Light, with `--shadow-sm`) / `Surface-3` (Dark, with subtle specular border) + bold `--ink` — calm, tactile, never a harsh inverted block!
6. **Sliders (`m-slider .ui-range`)**:
   - Refined `4px` rounded track (`var(--border-strong)` unfilled, `var(--cta-bg)` filled) and crisp `12px` circular thumb (`box-shadow: 0 1px 3px rgba(0,0,0,0.35)`).
7. **Grouped Cards & Setting Rows (`.ui-card-group`, `.ui-setting-row`)**:
   - New utility `.ui-card-group` (`background: var(--surface-1)`, `border: 1px solid var(--border-subtle)`, `border-radius: var(--radius-lg)`, `box-shadow: var(--shadow-sm)` in light) with `.ui-group-label` sitting **above** the card (`12px–13px`, `--muted`, `padding: 0 4px 8px`).
   - `.ui-setting-row` uses clean `14px 16px` padding and inset `border-bottom` (`margin-left: 16px` pseudo-divider or transparent on `:last-child`).

### Copy-Paste-Ready `packages/ui/src/styles.css`

```css
/* Required for every UI document, including independently bundled plugins. */
*, *::before, *::after { box-sizing: border-box !important; }
::backdrop { box-sizing: border-box !important; }
::file-selector-button { box-sizing: border-box !important; }
::-webkit-slider-thumb { box-sizing: border-box !important; }
::-webkit-slider-runnable-track { box-sizing: border-box !important; }
::-moz-range-thumb { box-sizing: border-box !important; }
::-moz-range-track { box-sizing: border-box !important; }
::-moz-range-progress { box-sizing: border-box !important; }
*, *::before, *::after { -webkit-tap-highlight-color: transparent; }

html, body {
  font-family: var(--font-sans);
  background: var(--bg-canvas);
  color: var(--ink);
  -webkit-font-smoothing: antialiased;
  text-rendering: optimizeLegibility;
}

.ui-button,
.ui-icon-button,
.ui-select-trigger,
.ui-segment,
.ui-accordion-trigger {
  font: inherit;
  color: inherit;
  cursor: pointer;
}

/* ── Buttons ──────────────────────────────────────────────────────────── */
.ui-button,
.ui-icon-button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 0.45rem;
  min-height: var(--ui-control-height, 2.25rem);
  padding: 0.45rem 1rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink);
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  line-height: 1.25;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing),
    transform var(--motion-duration) var(--motion-easing);
}

.ui-button:hover:not(:disabled),
.ui-icon-button:hover:not(:disabled) {
  background: var(--surface-hover);
  border-color: var(--border-strong);
}

.ui-button.primary {
  color: var(--cta-ink);
  background: var(--cta-bg);
  border-color: transparent;
  font-weight: 550;
}

.ui-button.primary:hover:not(:disabled) {
  background: var(--cta-hover);
  border-color: transparent;
}

.ui-button.danger {
  color: var(--danger);
  background: var(--danger-soft);
  border-color: transparent;
}

.ui-button.danger:hover:not(:disabled) {
  background: var(--danger-soft);
  border-color: var(--danger);
}

.ui-button.text-button,
.ui-icon-button {
  border-color: transparent;
  background: transparent;
}

.ui-button.text-button:hover:not(:disabled),
.ui-icon-button:hover:not(:disabled) {
  background: var(--surface-2);
  border-color: transparent;
}

.ui-icon-button {
  width: var(--ui-control-height, 2.25rem);
  padding: 0.45rem;
  flex-shrink: 0;
}

.ui-button:disabled,
.ui-icon-button:disabled {
  opacity: 0.42;
  cursor: default;
}

.ui-button:active:not(:disabled),
.ui-icon-button:active:not(:disabled),
.ui-select-trigger:active:not(:disabled),
.ui-segment:active:not(:disabled),
.ui-accordion-trigger:active:not(:disabled) {
  opacity: 0.78;
}

.ui-button.primary:active:not(:disabled) {
  background: var(--cta-hover);
  opacity: 0.86;
}

.ui-button > .ui-spinner {
  width: 1rem;
  height: 1rem;
}

/* ── Rounded Tonal Inputs ─────────────────────────────────────────────── */
.ui-field {
  display: block;
  min-width: 0;
  width: 100%;
  min-height: var(--ui-control-height, 2.25rem);
  padding: 0.55rem 0.9rem;
  font: inherit;
  font-size: var(--text-body, 0.875rem);
  color: var(--ink);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm, 10px);
  transition:
    border-color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    box-shadow var(--motion-duration) var(--motion-easing);
}

.ui-field.is-pill {
  border-radius: var(--radius-pill, 999px);
  padding-inline: 1rem;
}

.ui-field::placeholder {
  color: var(--ink-tertiary);
}

.ui-field:hover:not(:disabled) {
  border-color: var(--border-strong);
}

.ui-field:focus {
  outline: none;
  border-color: var(--focus);
  background: var(--surface-1);
}

.ui-field:disabled {
  opacity: 0.45;
}

.ui-field[aria-invalid="true"] {
  border-color: var(--danger);
}

/* ── Focus Visible Rings ──────────────────────────────────────────────── */
.ui-button:focus-visible,
.ui-icon-button:focus-visible,
.ui-field:focus-visible,
.ui-select-trigger:focus-visible,
.ui-segment:focus-visible,
.ui-accordion-trigger:focus-visible,
.ui-toggle:focus-visible,
.ui-range:focus-visible,
.ui-radio:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

/* ── Grouped Surface-1 Card & Setting Rows ────────────────────────────── */
.ui-group-label {
  margin: 0 0 0.5rem;
  padding: 0 0.25rem;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  color: var(--muted);
  letter-spacing: 0.01em;
}

.ui-card-group {
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
  overflow: hidden;
}

.ui-setting-row {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 1rem;
  min-height: 3.5rem;
  padding: 0.85rem 1rem;
  font-size: var(--text-body, 0.875rem);
}

.ui-setting-row + .ui-setting-row::before {
  content: '';
  position: absolute;
  top: 0;
  left: 1rem;
  right: 0;
  height: 1px;
  background: var(--border-subtle);
}

.ui-setting-label {
  min-width: 0;
  color: var(--ink);
  font-weight: 450;
}

.ui-setting-hint {
  display: block;
  margin-top: 0.2rem;
  color: var(--muted);
  font-size: var(--text-micro, 0.75rem);
  line-height: 1.45;
}

.ui-divider {
  border: 0;
  border-top: 1px solid var(--border-subtle);
  margin: 1rem 0;
}

.ui-message {
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.6;
}

.ui-message.error {
  color: var(--danger);
}

.ui-empty {
  display: grid;
  justify-items: center;
  align-content: center;
  gap: 0.85rem;
  min-height: 10rem;
  color: var(--muted);
  font-size: var(--text-body, 0.875rem);
  text-align: center;
}

/* ── Switches & Checkboxes ────────────────────────────────────────────── */
m-switch,
m-checkbox {
  display: inline-flex;
  align-items: center;
  gap: 0.6rem;
  min-height: 2.75rem;
  flex-shrink: 0;
}

m-switch[disabled],
m-checkbox[disabled],
m-slider[disabled],
m-select[disabled],
m-segmented[disabled] {
  opacity: 0.45;
  cursor: default;
}

.ui-toggle {
  -webkit-appearance: none;
  appearance: none;
  margin: 0;
  flex-shrink: 0;
  width: 2.5rem;
  height: 1.375rem;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  cursor: pointer;
  position: relative;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing);
}

.ui-toggle::after {
  content: '';
  position: absolute;
  width: 1rem;
  height: 1rem;
  left: 0.125rem;
  top: 0.125rem;
  background: var(--muted);
  border-radius: 50%;
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.24);
  transition:
    transform var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.ui-toggle:checked {
  background: var(--cta-bg);
  border-color: transparent;
}

.ui-toggle:checked::after {
  transform: translateX(1.125rem);
  background: var(--cta-ink);
}

.ui-toggle:disabled {
  cursor: default;
}

m-checkbox .ui-toggle {
  width: 1.15rem;
  height: 1.15rem;
  border-radius: var(--radius-xs, 6px);
}

m-checkbox .ui-toggle:not(:checked) {
  border-color: var(--border-strong);
  background: var(--surface-2);
}

m-checkbox .ui-toggle::after {
  width: 0.625rem;
  height: 0.375rem;
  left: 0.2rem;
  top: 0.25rem;
  border-left: 2px solid var(--cta-ink);
  border-bottom: 2px solid var(--cta-ink);
  border-radius: 0;
  box-shadow: none;
  background: transparent;
  opacity: 0;
  transform: rotate(-45deg);
}

m-checkbox .ui-toggle:checked::after {
  opacity: 1;
  transform: rotate(-45deg);
  background: transparent;
}

/* ── Radio ────────────────────────────────────────────────────────────── */
.ui-radio {
  -webkit-appearance: none;
  appearance: none;
  width: 1.05rem;
  height: 1.05rem;
  margin: 0;
  border: 1.5px solid var(--border-strong);
  border-radius: 50%;
  background: var(--surface-2);
  flex-shrink: 0;
  cursor: pointer;
  transition:
    border-color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.ui-radio:checked {
  border: 0.32rem solid var(--cta-bg);
  background: var(--cta-ink);
}

.ui-radio:disabled {
  opacity: 0.45;
  cursor: default;
}

/* ── Sliders ──────────────────────────────────────────────────────────── */
m-slider {
  display: block;
  min-width: 0;
  width: 100%;
}

.ui-range {
  -webkit-appearance: none;
  appearance: none;
  display: block;
  width: 100%;
  height: 2rem;
  margin: 0;
  background: transparent;
  cursor: pointer;
}

.ui-range::-webkit-slider-runnable-track {
  height: 0.25rem;
  border-radius: var(--radius-pill, 999px);
  background: linear-gradient(
    to right,
    var(--cta-bg) var(--ui-value, 0%),
    var(--border-strong) var(--ui-value, 0%)
  );
}

.ui-range::-webkit-slider-thumb {
  -webkit-appearance: none;
  width: 0.8rem;
  height: 0.8rem;
  margin-top: -0.275rem;
  border: 0;
  border-radius: 50%;
  background: var(--cta-bg);
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.35);
}

.ui-range::-moz-range-track {
  height: 0.25rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--border-strong);
}

.ui-range::-moz-range-progress {
  height: 0.25rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--cta-bg);
}

.ui-range::-moz-range-thumb {
  width: 0.8rem;
  height: 0.8rem;
  border: 0;
  border-radius: 50%;
  background: var(--cta-bg);
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.35);
}

.ui-range:disabled {
  cursor: default;
}

/* ── Selects & Elevated Dropdown Menu ─────────────────────────────────── */
m-select {
  display: inline-grid;
  max-width: 100%;
  min-width: 0;
}

m-select option {
  display: none;
}

.ui-select-trigger {
  display: inline-flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.65rem;
  width: 100%;
  min-height: var(--ui-control-height, 2.25rem);
  padding: 0.4rem 0.85rem;
  border: 1px solid var(--border-subtle);
  background: var(--surface-2);
  color: var(--ink);
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  text-align: left;
  border-radius: var(--radius-pill, 999px);
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing);
}

.ui-select-trigger:hover:not(:disabled) {
  background: var(--surface-hover);
  border-color: var(--border-strong);
}

.ui-select-trigger > span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.ui-select-trigger::after {
  content: '';
  width: 0.42rem;
  height: 0.42rem;
  flex-shrink: 0;
  margin: 0 0.15rem 0.16rem;
  border-right: 1.5px solid var(--muted);
  border-bottom: 1.5px solid var(--muted);
  transform: rotate(45deg);
}

.ui-select-menu {
  position: fixed;
  z-index: 1000;
  overflow: auto;
  overscroll-behavior: contain;
  padding: 0.25rem;
  background: var(--surface-3);
  color: var(--ink);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md, 12px);
  box-shadow: var(--shadow-md);
  opacity: 0;
  transform: translateY(-0.25rem);
  transition:
    opacity var(--motion-duration) var(--motion-easing),
    transform var(--motion-duration) var(--motion-easing);
}

.ui-select-menu.is-open {
  opacity: 1;
  transform: translateY(0);
}

.ui-select-option {
  display: block;
  width: 100%;
  min-height: 2.35rem;
  padding: 0.45rem 0.7rem;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: inherit;
  text-align: left;
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  cursor: pointer;
  overflow-wrap: anywhere;
  transition: background var(--motion-duration) var(--motion-easing);
}

.ui-select-option[aria-selected="true"] {
  background: var(--surface-2);
  font-weight: 600;
}

.ui-select-option.is-active,
.ui-select-option:hover:not(:disabled) {
  background: var(--surface-hover);
}

.ui-select-option:disabled {
  opacity: 0.45;
  cursor: default;
}

/* ── Modern Segmented Controls ────────────────────────────────────────── */
m-segmented {
  display: inline-flex;
  gap: 0.2rem;
  flex-wrap: wrap;
  padding: 0.2rem;
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
}

.ui-segment {
  flex: 1;
  min-height: 2rem;
  padding: 0.35rem 0.8rem;
  white-space: nowrap;
  border: 1px solid transparent;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  transition:
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    box-shadow var(--motion-duration) var(--motion-easing);
}

.ui-segment:hover:not(:disabled) {
  color: var(--ink);
}

.ui-segment[aria-pressed="true"] {
  background: var(--surface-1);
  color: var(--ink);
  font-weight: 600;
  border-color: var(--border-subtle);
  box-shadow: var(--shadow-sm);
}

:root[data-appearance="dark"] .ui-segment[aria-pressed="true"] {
  background: var(--surface-3);
  border-color: var(--border-strong);
}

@media (prefers-color-scheme: dark) {
  :root[data-appearance="system"] .ui-segment[aria-pressed="true"] {
    background: var(--surface-3);
    border-color: var(--border-strong);
  }
}

.ui-segment:disabled {
  cursor: default;
}

/* ── Accordions ───────────────────────────────────────────────────────── */
m-accordion {
  display: block;
}

.ui-accordion-trigger {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 1rem;
  width: 100%;
  min-height: 2.75rem;
  padding: 0.5rem 0;
  border: 0;
  background: transparent;
  text-align: left;
  color: var(--ink-secondary);
  font-size: inherit;
  font-weight: 500;
}

.ui-accordion-trigger::after {
  content: '+';
  font-size: 1rem;
  color: var(--muted);
}

.ui-accordion-trigger[aria-expanded="true"]::after {
  content: '−';
}

.ui-accordion-content {
  overflow: hidden;
}

.ui-accordion-inner {
  padding: 0.5rem 0 0.75rem;
}

/* ── Progress, Spinner & Skeletons ────────────────────────────────────── */
.ui-progress {
  height: 0.375rem;
  overflow: hidden;
  background: var(--surface-2);
  border-radius: var(--radius-pill, 999px);
}

.ui-progress > span {
  display: block;
  height: 100%;
  border-radius: var(--radius-pill, 999px);
  background: var(--cta-bg);
  transition: width var(--motion-duration) var(--motion-easing);
}

.ui-spinner {
  display: inline-block;
  width: 1.4rem;
  height: 1.4rem;
  border: 2px solid currentColor;
  border-right-color: transparent;
  border-radius: 50%;
  animation: ui-spin var(--motion-loading-duration, 0.9s) linear infinite;
  flex-shrink: 0;
}

.ui-sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

.ui-skeleton {
  display: grid;
  gap: 0.65rem;
  width: 100%;
  pointer-events: none;
}

.ui-skeleton-line {
  display: block;
  height: 0.8rem;
  min-width: 0;
  border-radius: var(--radius-xs, 6px);
  background: var(--surface-2);
  animation: ui-skeleton-breathe calc(var(--motion-duration) * 6) var(--motion-easing) infinite alternate;
}

.ui-skeleton-line:last-child:not(:first-child) {
  width: 65%;
}

.ui-skeleton.is-cover {
  aspect-ratio: 16 / 9;
}

.ui-skeleton.is-cover > .ui-skeleton-line {
  height: 100%;
  border-radius: var(--radius-md, 12px);
}

.ui-skeleton.has-height > .ui-skeleton-line {
  height: 100%;
}

@keyframes ui-spin {
  to { transform: rotate(360deg); }
}

@keyframes ui-skeleton-breathe {
  from { opacity: 0.5; }
  to { opacity: 0.95; }
}

@media (prefers-reduced-motion: reduce) {
  .ui-spinner,
  .ui-skeleton-line { animation: none; }
  .ui-select-menu { transition: none; }
}

[hidden] {
  display: none !important;
}
```

---

## 4. Per-Page & Per-Component Redesign Blueprint

Every page and shared component below is locked directly to the three approved North-Star Mockups (`Dark Watch`, `Dark Ranking + Mobile Settings`, `Light Watch`).

### 4.1 Shell, Frame & Shared Overlays

#### `AppShell.vue` (`apps/web/src/components/app-shell/AppShell.vue`)
- **Topbar Chrome**:
  - Height `56px` (`3.5rem`) on Desktop/Pad, `48px` (`3rem`) on Phone; `background: var(--bg-canvas)` with crisp `border-bottom: 1px solid var(--border-subtle)`. **ZERO `backdrop-filter`.**
  - **Desktop/Pad (`> 600px`)**:
    - Left: Subtle brand wordmark `MiaoBili` (clean monochrome icon + `font-weight: 650`, `15px`, clicking navigates `/home`).
    - Center: Pill navigation track (`.top-nav`):
      - Light mode: `#ECEEF2` (`--surface-2`) capsule track (`padding: 3px`, `border-radius: 999px`) where `.router-link-active` sits on `--surface-1` (`#FFFFFF`) with `--shadow-sm` and `--ink` semibold text.
      - Dark mode: Clean centered row with `.router-link-active` wrapped in `--surface-2` (`#1F2128`) capsule pill (`border: 1px solid var(--border-subtle)`, `padding: 6px 14px`, `border-radius: 999px`, `--ink` semibold); inactive links in `--muted`.
    - Right utilities: Circular `36px` icon buttons (`--radius-pill`, `--surface-2` hover), `28px` user avatar with subtle `1px solid var(--border-strong)` ring, compact `--live` unread dot on Messages bell.
  - **Mobile (`<= 600px` / bottom-nav mode)**:
    - Displays clean single `mobileTitle` (`16px` `font-weight: 650`, `-0.015em`).
    - **Mobile Header Deduplication Contract**: Every route whose title appears in `AppShell.mobileTitle` (`离线缓存`, `历史`, `设置`, `消息`, `排行榜`, `扩展插件`, `直播`) MUST hide its redundant in-page `<h1>` at `@media (max-width: 600px)` (and under `.nav-mode-bottom`).
  - **Bottom Navigation Bar**:
    - Elevated `background: var(--surface-1)` with `border-top: 1px solid var(--border-subtle)` (Light: subtle `0 -1px 6px rgba(15,23,42,0.04)`).
    - Active tab gets a crisp top capsule highlight around the icon (`width: 44px; height: 26px; border-radius: 999px; background: var(--surface-2)`) + bright `--ink` label (`11px` `font-weight: 600`); inactive icons & labels in `--muted`.
  - **Session Expiry Banner**: Rounded tonal strip (`background: var(--surface-1)`, `border-bottom: 1px solid var(--border-subtle)`), `--danger` status dot, capsule `重新扫码登录` pill.

#### `PageFrame.vue` (`apps/web/src/components/app-shell/PageFrame.vue`)
- `background: var(--bg-canvas)` (never flat `#141414`/`#FFFFFF`).
- Desktop padding `20px 32px` (`1.25rem 2rem`); Pad/narrow `16px 20px`; Phone `12px 14px`. Preserve `is-wide` (`78rem`) and `is-watch-page` mobile `padding-top: 0`.

#### `EditorialTabs.vue`, `UiPopover.vue`, `UiDrawer.vue`, `ModalDialog.vue`, `CommandPalette.vue`, `MiniPlayerBar.vue`, `ImageGalleryLightbox.vue`
- **`EditorialTabs.vue`**: Add clean `pill` style default (or prop `variant?: 'pill' | 'underline'`, defaulting to sleek capsule pills where active tab sits on `--surface-2` in dark / `--surface-1` + `--shadow-sm` in light with `border-radius: 999px`, `min-height: 34px`, `padding: 0 14px`; keep `underline` option refined with `2px` rounded bar and zero harsh container bottom cage when `borderless`).
- **`UiPopover.vue`**: `background: var(--surface-3)`, `border: 1px solid var(--border-strong)`, `border-radius: var(--radius-md)`, `padding: 4px`, `box-shadow: var(--shadow-md)`. Menu rows `border-radius: 8px`.
- **`UiDrawer.vue`**: `background: var(--surface-1)`, `border-radius: var(--radius-lg) var(--radius-lg) 0 0` (bottom sheet) or `var(--radius-lg) 0 0 var(--radius-lg)` (right sheet), `border: 1px solid var(--border-subtle)`, `box-shadow: var(--shadow-lg)`, calm `--scrim-backdrop`, **zero `backdrop-filter`**.
- **`ModalDialog.vue`**: `background: var(--surface-3)`, `border: 1px solid var(--border-strong)`, `border-radius: var(--radius-lg)`, `padding: 20px 24px`, `box-shadow: var(--shadow-lg)`, calm `--scrim-backdrop`.
- **`CommandPalette.vue`**: `Surface-3` `16px` modal, rounded pill search field (`Surface-2`), `8px` highlighted command rows, `--radius-xs` (`6px`) `Surface-2` keyboard shortcut badges (`font-family: var(--font-mono)`).
- **`MiniPlayerBar.vue`**: Elevated `Surface-1` floating dock (`border-top: 1px solid var(--border-strong)` on mobile; on desktop, sleek inset floating bar `border-radius: var(--radius-lg)`, `margin: 0 16px 12px`, `box-shadow: var(--shadow-md)`), `8px` rounded cover thumbnail, circular `36px` play/pause/next/close icon pills, `2px` top progress accent strip. **Zero `backdrop-filter`.**
- **`ImageGalleryLightbox.vue`**: Calm `rgba(8, 9, 12, 0.92)` overlay, circular `Surface-2` (`rgba(255,255,255,0.12)`) prev/next/close/zoom pills (`40px`), rounded pill page counter `1 / 4` (`tabular-nums`).

---

### 4.2 Media Cards & Grids

#### `VideoTile.vue` + `MediaCover.vue` + `VideoTileContextMenu.vue`
- **Cover (`MediaCover` inside `.cover`)**:
  - `border-radius: var(--radius-md)` (`12px`) on grid view; `8px` (`--radius-sm` / `8px`) on compact horizontal mobile row (`<= 600px`).
  - Subtle inner hairline overlay `.cover::after { content: ''; position: absolute; inset: 0; border-radius: inherit; box-shadow: inset 0 0 0 1px var(--border-inner); pointer-events: none; }` so dark thumbnails (`05 火柴人 VS 数学`) never dissolve into `#0E0F12` and white thumbnails never vanish into `#FFFFFF`.
  - **Preserve `mediaTransition.ts`**: Do NOT apply CSS `transform` to `MediaCover` root itself; apply subtle hover zoom (`transform: scale(1.025)`, `transition: transform 240ms var(--motion-easing)`) ONLY on the inner `<img>` at `@media (hover: hover) and (pointer: fine)` and disable under `prefers-reduced-motion`.
  - **Duration Badge**: `bottom: 6px; right: 6px; padding: 2px 6px; border-radius: var(--radius-xs)` (`6px`), `background: var(--media-badge-bg)`, `color: #F2F3F5`, `font-size: 0.6875rem` (`11px`), `font-weight: 550`, `tabular-nums`.
  - **Watch Progress Bar**: `height: 3px`, track `rgba(14,15,18,0.58)`, fill `var(--accent)` (`#FB7299`) or crisp `#F2F3F5` clipped neatly inside the `12px` rounded cover.
- **Typography & Menu Alignment**:
  - `.caption`: `padding-top: 10px; gap: 4px`.
  - `.caption-head`: `grid-template-columns: minmax(0, 1fr) 28px; align-items: start; gap: 4px`.
  - `.title-btn strong`: `font-size: var(--text-body)` (`14px`), `font-weight: 500`, `line-height: 1.45`, `-webkit-line-clamp: 2`, `color: var(--ink)`.
  - `.rank-numeral`: `font-size: 0.9375rem` (`15px`), `font-variant-numeric: tabular-nums`, `margin-right: 6px`; Top 3 (`is-top`): `font-weight: 650; color: var(--ink)`; 4+: `font-weight: 500; color: var(--muted)`.
  - `.tile-menu-btn`: Visual `28px × 28px` circular button (`border-radius: 999px`) optically centered to the first line of the title (`margin-top: -3px; margin-right: -4px`), expanding tap area via transparent padding/hit box (`40px` desktop / `44px` mobile) without pushing the title out of alignment.
  - `.meta-row`: `font-size: var(--text-meta)` (`13px` desktop / `12px` mobile), `color: var(--muted)`, `tabular-nums`, crisp middle dot `·`.
- **`VideoTileContextMenu.vue`**:
  - Menu container: `background: var(--surface-3)`, `border: 1px solid var(--border-strong)`, `border-radius: var(--radius-md)` (`12px`), `padding: 4px`, `box-shadow: var(--shadow-md)`.
  - Menu items: `border-radius: 8px`, `min-height: 38px` (`44px` coarse), hover `background: var(--surface-hover)`.
  - Toast: Elevated dark/light capsule (`border-radius: var(--radius-pill)`, `background: var(--surface-3)`, `color: var(--ink)`, `border: 1px solid var(--border-strong)`, `box-shadow: var(--shadow-md)`, `padding: 8px 16px`).

---

### 4.3 Hero Surface: Watch Page & Comments Studio

#### `VideoDetailView.vue` (`apps/web/src/pages/video-detail/components/VideoDetailView.vue`)
Matches the **Dark Watch** & **Light Watch** North-Star Mockups pixel-for-pixel:
- **Compact Top Back Bar (`.detail-topbar`)**:
  - Height `32px`, `margin-bottom: 10px` (kills the 56px dead vertical chasm). `← 返回` rendered as a clean ghost pill (`padding: 4px 10px 4px 6px`, `margin-left: -6px`, `font-size: 13px`, `color: var(--muted)`, hover `--ink` + `--surface-2` pill).
- **Desktop/Pad Two-Column Pinned Grid (`.watch-grid.is-desktop`)**:
  - Preserve pinned viewport architecture (`grid-template-columns: minmax(0, 1fr) 23.5rem` on `1000px–1360px`, `minmax(0, 1fr) 25rem` on `>= 1360px`, `gap: 24px`).
- **Player Stage Frame (`.media-entry`)**:
  - Desktop/Pad: `border-radius: var(--radius-md)` (`12px`), `overflow: hidden`, subtle hairline `box-shadow: 0 0 0 1px var(--border-inner)`.
  - Mobile (`<= 999px`): Preserve sticky edge-to-edge top video stage (`border-radius: 0`, hairline `border-bottom: 1px solid var(--border-subtle)`).
  - **Preserve `mediaTransition.ts`**: Keep `MediaCover` `data-media-key` and direct stage host geometry untouched.
- **Video Title & Metadata**:
  - `.video-title`: `font-size: var(--text-title)` (`20px`, `17px` mobile), `font-weight: 600`, `line-height: 1.38`, `letter-spacing: -0.015em`, `margin-top: 14px`.
  - Meta subline (plays · publish date · likes · danmaku): `font-size: var(--text-meta)` (`13px`), `color: var(--muted)`, `tabular-nums`, `margin-top: 6px`.
- **Resume Watch Prompt (`.resume-banner`)**:
  - Elevated compact `Surface-1` pill/card (`border-radius: var(--radius-md)`, `border: 1px solid var(--border-subtle)`, `padding: 8px 12px`), `继续观看` soft pill trigger + circular `×` dismiss.
- **Elevated Description Card (`.description`)**:
  - Replaces bare floating `简介 -` accordion!
  - Styled as a sleek **`Surface-1` rounded card** (`background: var(--surface-1)`, `border: 1px solid var(--border-subtle)`, `border-radius: var(--radius-md)` (`12px`), `padding: 12px 16px`, `box-shadow: var(--shadow-sm)` in light, `margin-top: 14px`).
  - Collapsed state shows a 1–2 line muted preview of the description (or `简介` when short) with a right-aligned `展开` pill/text action (`color: var(--ink-secondary)`, `font-size: 13px`).
  - Expanded state shows full rich description (`line-height: 1.65`, `color: var(--ink-secondary)`) with clickable timestamp pills (`Surface-2`, `6px` radius, `tabular-nums`) and **rounded `#tag` pill chips** (`background: var(--surface-2)`, `border-radius: 999px`, `padding: 4px 12px`, `font-size: 12px`, `color: var(--ink-secondary)`, hover `background: var(--surface-hover); color: var(--ink)`).
- **Elevated Right-Rail Watch Panel (`.watch-side` on Desktop/Pad)**:
  - Enclosed inside a **`Surface-1` (`#16171C` Dark / `#FFFFFF` Light) elevated panel** (`border: 1px solid var(--border-subtle)`, `border-radius: var(--radius-lg)` (`16px`), `box-shadow: var(--shadow-sm)`, `display: flex; flex-direction: column; overflow: hidden`). Internal scroll body scrolls cleanly at 60fps (**ZERO `backdrop-filter`**).
  - **SINGLE Unified Panel Header (`height: 48px`, `padding: 0 14px`, `border-bottom: 1px solid var(--border-subtle)`, `display: flex; align-items: center; justify-content: space-between; gap: 8px`)**:
    - **Left**: Compact pill tab switcher (`评论 1.2k`, `相关与选集`, optional `字幕`). Active tab sits in `Surface-2` capsule (`padding: 5px 12px`, `border-radius: 999px`, `font-weight: 600`, `color: var(--ink)`) in Dark, or crisp underline + semibold in Light (matching both North-Star mockups!).
    - **Right**: When `评论` tab is active, renders inline sort toggle `按热度 / 按时间` (`font-size: 12.5px`, active `--ink` semibold, `/` separator `--ink-tertiary`, inactive `--muted`). **ZERO duplicate `评论 3200` row!**
- **Mobile Watch Tabs (`<= 999px`)**:
  - Clean horizontal tab bar (`简介 | 评论 3.2k | 选集 | 字幕`) with `Surface-1` background & bottom hairline; when `评论` is active, show compact right-aligned `按热度 / 按时间` inline right above the pill composer — still ZERO duplicate `评论 3200` title!

#### `VideoInteractBar.vue` (`apps/web/src/components/video/VideoInteractBar.vue`)
- **Unified Creator + Capsule Action Strip**:
  - Desktop/Pad (`>= 640px`): Single horizontal flex row (`display: flex; align-items: center; justify-content: space-between; gap: 12px; flex-wrap: wrap; margin-top: 14px`).
  - Left group (Creator): `36px` circular avatar + Author name (`14px` semibold `--ink`) + optional follower count (`12px` `--muted`) + Follow button:
    - Not following: Soft primary capsule (`background: var(--cta-bg); color: var(--cta-ink); border-radius: 999px; height: 34px; padding: 0 16px`).
    - Following: Calm `Surface-2` capsule (`✓ 已关注`, `border: 1px solid var(--border-subtle); color: var(--ink-secondary); border-radius: 999px; height: 34px; padding: 0 14px`).
  - Right group (Action Pills): Horizontal strip (`gap: 8px`) of `Surface-2` capsule chips (`height: 34px` desktop / `38px` mobile with `44px` hit target, `padding: 0 14px`, `border-radius: 999px`, `border: 1px solid var(--border-subtle)`, `font-size: 13px`, `font-weight: 500`, `tabular-nums`):
    - `[ 👍 2.7万 ]`, `[ 🪙 2万 ]`, `[ ★ 9884 ]`, and circular `[ ⋯ ]` (`34px × 34px`, `border-radius: 999px`).
    - **Active Like / Coin / Favorite Feedback**: Icon turns **`var(--accent)`** (`#FB7299` Dark / `#E04E78` Light), pill background shifts to **`var(--accent-soft)`**, pill border shifts to **`var(--accent-border)`**, count text stays crisp `--ink` (or `--accent-ink`).
  - More dropdown (`⋯`) uses `Surface-3`, `12px` radius, `--shadow-md`.

#### `CommentSection.vue` + `CommentItem.vue`
- **Removals (Mandatory Cleanup)**:
  1. **REMOVE duplicate `<h2>评论 {{ totalCountLabel }}</h2>`** (`CommentSection.vue` header) when rendered inside Watch right rail (pass `embedded?: boolean` or controlled `sort` prop/emits from `VideoDetailView`, keeping compact `按热度 / 按时间` bar ONLY on standalone/mobile when rail header doesn't own it).
  2. **REMOVE `只看 UP 主` toggle** (`upOnly` ref & `.up-only-tab` button) — deceptive over paginated pages and clutters mobile headers.
  3. **REMOVE `筛选已加载评论` filter bar** (`keywordFilter` ref & `.comment-filter-bar`).
- **Rounded Pill Composer**:
  - Replaces bare bottom-border `<textarea>`!
  - Collapsed state: Full capsule pill (`background: var(--surface-2)`, `border: 1px solid var(--border-subtle)`, `border-radius: 999px`, `min-height: 40px`, `padding: 4px 6px 4px 16px`, `display: flex; align-items: center; gap: 6px`), with placeholder `发一条友善的评论...` and inline muted emoji trigger + circular send icon button inside the right edge!
  - Focused / Expanded state: Smoothly opens to `border-radius: 14px`, `border-color: var(--border-strong)`, showing multiline textarea + clean bottom action bar (`Smile` emoji popover trigger + compact primary capsule `发送`).
- **Single-Row `CommentItem.vue` Layout**:
  - `32px` avatar (`28px` sub-reply), `gap: 10px`, vertical padding `12px 14px`, separated by whisper inset hairline (`margin-left: 52px; border-bottom: 1px solid var(--border-subtle)`).
  - Author row: Semibold `13px` `--ink` + subtle compact `Surface-2` pill badges (`置顶`, `UP`, optional `LV6` when `showCommentBadges` enabled — `font-size: 11px; padding: 1px 6px; border-radius: 6px`).
  - Body: `13.5px–14px`, `line-height: 1.58`, `color: var(--ink-secondary)` (or `--ink` for root comments).
  - Picture thumbnails: `border-radius: 8px`, `1px solid var(--border-inner)`.
  - **Unified Single-Row Footer (`.comment-meta`)**:
    - `display: flex; align-items: center; flex-wrap: nowrap; gap: 6px; font-size: 12px; color: var(--muted); tabular-nums;`
    - Format: `2022-09-03 · 广东 · 赞 4280 · 回复` (compact `点赞` icon + count + `回复` on the SAME horizontal baseline; put `复制` / `删除` as subtle trailing hover action or compact icon so nothing wraps onto a broken second row on 320px!).
    - Active like icon uses `color: var(--accent)`.
  - Sub-reply composer uses the same rounded `Surface-2` (`12px` radius) style — zero bare underline inputs!
  - Sub-replies container uses subtle `Surface-2` tinted left thread (`border-left: 2px solid var(--border-strong); padding-left: 12px; margin-top: 8px`).

#### `RelatedVideosList.vue`, `WatchQueuePanel.vue`, `FavoritePickerDialog.vue`, `SubtitleLyricsPanel.vue`
- **`RelatedVideosList.vue`**: Each related item is a clean horizontal row (`padding: 8px 10px`, `border-radius: 10px`, hover `background: var(--surface-2)`) with `120px × 68px` `8px`-radius cover (`inset 0 0 0 1px var(--border-inner)`), 2-line `13px` title (`line-height: 1.42`), muted author & play count. Remove harsh 1px dividers between every row.
- **`WatchQueuePanel.vue`**: Active episode/chapter row uses a sleek rounded `Surface-2` pill/card highlight (`border-radius: 10px`, `border: 1px solid var(--border-subtle)`, `--ink` semibold + subtle `--accent` playing indicator dot) instead of a stark 2px vertical white bar! Filter inputs (if any for local queue) use rounded `Surface-2` pill style.
- **`FavoritePickerDialog.vue`**: Clean `Surface-3` modal with rounded `10px` selectable folder rows (`hover: Surface-2`, checkbox + folder title + tabular count) and soft capsule `完成` CTA.
- **`SubtitleLyricsPanel.vue`**: Active synced lyric line highlighted in `Surface-2` rounded row (`border-radius: 10px`, `padding: 8px 12px`, `--ink` semibold); inactive lines calm `--muted`; pill search/offset/loop controls.

---

### 4.4 Player Chrome & Live Streaming

#### `PlayerView.vue` + Player Side Panels
- **Video HUD Scrim**:
  - Smooth multi-stop bottom gradient (`linear-gradient(to top, rgba(10,11,14,0.82) 0%, rgba(10,11,14,0.38) 55%, transparent 100%)`) — zero muddy flat black bars.
  - **Kill Ugly Top-Right PiP Corner Box**: Remove rectangular grey gradient behind the PiP button; style PiP as a clean circular floating pill (`36px × 36px`, `border-radius: 999px`, `background: rgba(14,15,18,0.56)`, `border: 1px solid rgba(255,255,255,0.12)`, fades with HUD).
  - Bottom controls: Circular `36px` hover pills (`rgba(255,255,255,0.14)`), crisp `4K 60` / speed pill badge (`rgba(255,255,255,0.14)`, `border-radius: 6px`, `tabular-nums`), sleek `3px` progress track expanding smoothly to `5px` on hover with `12px` white dot thumb.
  - Videoshot scrub preview card: `border-radius: 10px`, `1px solid rgba(255,255,255,0.16)`, `box-shadow: var(--shadow-lg)`.
- **Settings Hub Sidebar (CRITICAL FIX)**:
  - **REMOVE DUPLICATE `扩展与工具` HEADING** (`PlayerView.vue:1945–1971`)! Organize cleanly into two distinct groups:
    1. `播放与练习` (`练习工具箱` -> opens studio tabs, `纯听省电模式` switch, `字幕与歌词`, `定时关闭`, `画面比例与镜像`)
    2. `音效与插件` (`音效与音频插件` row, `音频场景`, `媒体信息`)
  - Sidebar container: Deep translucent obsidian panel (`rgba(18, 19, 24, 0.94)`, `border-left: 1px solid rgba(255,255,255,0.08)` — **zero `backdrop-filter`**), grouped rounded `12px` inner cards (`rgba(255,255,255,0.05)`), `10px` hover rows.
- **Player Sub-Panels** (`DanmakuComposer`, `DanmakuPanel`, `LoopPanel`, `MediaInfoPanel`, `PlayerQueuePanel`, `PracticeStudioPanel`, `SleepTimerPanel`, `AudioFocusStage`, `ShortcutHelpDialog`):
  - `DanmakuComposer`: Rounded pill bar (`border-radius: 999px`, `Surface-2` / translucent pill in fullscreen) with inline color dot picker & circular send pill.
  - `ShortcutHelpDialog`: `Surface-3` modal with grouped `Surface-2` `<kbd>` pills (`border-radius: 6px`, `border: 1px solid var(--border-strong)`, `font-family: var(--font-mono)`).
  - `AudioFocusStage`: Calm centered obsidian album-art stage (`16px` rounded cover with subtle `--shadow-lg` glow, clean typography, pill controls).

#### `LivePageView.vue` & `LiveRoomView.vue`
- **`LivePageView.vue` (Live Plaza)**:
  - Top tabs (`关注主播`, `热门直播`) rendered in sleek pill style (`EditorialTabs`).
  - Live cards: `12px` rounded 16:9 covers with `inset 0 0 0 1px var(--border-inner)` hairline AND top-left compact **`LIVE` pill badge** (`background: rgba(14,15,18,0.78)`, `border-radius: 999px`, `padding: 2px 8px`, `6px` pulsing **`var(--live)`** dot + `LIVE` micro text, `font-size: 11px`).
  - Below cover: 2-line title (`14px` semibold), author + tabular viewer count (`4.2万人气 · 游戏赛事`) with clean subtle `--live` indicator dot (replacing the dull grey bullet!).
  - Guest login gate uses soft capsule `.primary` CTA.
- **`LiveRoomView.vue` (Live Room)**:
  - **Stage & Auto-Hide Non-Overlapping Controls**:
    - `12px` rounded video stage on Desktop/Pad with `1px solid var(--border-inner)`.
    - `.live-controls` **AUTO-HIDES after 2.5s of pointer inactivity** (reveals smoothly on pointer move/tap/focus-within/pause, with `opacity: 0; pointer-events: none` when idle so it NEVER blocks live broadcast news lower-thirds!).
    - Clean bottom gradient scrim, compact circular control buttons, crisp `直播中` pill with **`var(--live)`** pulsing dot, refined `3px` volume slider with `12px` circular thumb (killing the oversized white ball!), rounded `Surface-3` quality popover (`12px` radius).
  - **Anchor Info Bar**:
    - Elevated `Surface-1` rounded strip (`12px` radius, `padding: 12px 16px`, `border: 1px solid var(--border-subtle)`) below stage: `40px` avatar, room title + anchor/viewers/partition metadata, and **soft capsule Follow CTA** (`#EDEEF0` dark / `#181A1F` light when unfollowed; `Surface-2` `已关注` pill when followed — killing the blinding white brick!).
  - **Elevated `Surface-1` Chat Panel**:
    - Enclosed inside a **`Surface-1` `16px` rounded panel** (`border: 1px solid var(--border-subtle)`, `box-shadow: var(--shadow-sm)` in light) — completely removing the ugly 1px vertical/horizontal `<frameset>` borders!
    - Header (`height: 46px`, `padding: 0 16px`, subtle bottom hairline): `实时聊天` left + subtle connection pill (`已连接` with tiny green/calm indicator dot) right.
    - Chat composer footer (`padding: 10px 12px`): **Rounded `Surface-2` full-pill composer** (`border-radius: 999px`, `发一条弹幕...`) with inline circular send button inside the pill — completely killing the 2012 bare underline input!

---

### 4.5 Settings & Blocklist

#### `SettingsPageView.vue` (`apps/web/src/pages/settings/components/SettingsPageView.vue`)
Matches the **Mobile Grouped Settings** North-Star Mockup (and scales symmetrically to a centered `680px` column on Desktop/Pad):
- **Single Clean Header**: On Phone (`<= 600px` / bottom-nav mode), topbar displays `设置` (or a clean single large title without repeating `设置` twice). On Desktop, compact `设置` `<h1>` (`20px` semibold) above the first section.
- **Grouped `Surface-1` Rounded Cards (`.ui-card-group`)**:
  - Group settings cleanly into logical cards with **muted section labels ABOVE each card** (`12.5px`, `color: var(--muted)`, `margin: 0 0 8px 4px`):
    1. `账号` (Login status / Space link / Logout capsule)
    2. `外观与导航` (Theme `m-segmented` pill control: `跟随系统 | 浅色 | 深色`, Mobile nav `m-segmented`: `自动 | 底部 | 顶部`, nav switches: `动态`, `消息`, `直播`, `离线缓存`)
    3. `播放与画质` (Video quality `UiSelect` pill, Audio quality `UiSelect` pill, switches: `自动连播下一首`, `后台迷你播放条`, `断点续播`, `视频章节分段`, `启动时恢复队列`, `弹幕`, `字幕`)
    4. `浏览与屏蔽` (Switches: `首页分类`, `搜索发现`, `评论区`, `相关推荐`, `评论等级徽章`, `断点提示` + embedded `BlocklistSettingsSection`)
    5. `插件与存储` (`扩展插件` chevron row, `备份与迁移` with consistent secondary pill `导入备份` + `导出备份`, `本地缓存` with tabular size + pill `清理缓存`, `快捷键`, `关于与诊断` expandable inside card)
  - Inside every card, rows use `padding: 14px 16px` with **inset `16px`-left hairlines** (`var(--border-subtle)`) and zero bottom hairline on the last row.
  - Consistent button weights everywhere (never mix bare ghost text `导入备份` next to a boxy bordered `导出备份`).

#### `BlocklistSettingsSection.vue` (`apps/web/src/pages/settings/components/BlocklistSettingsSection.vue`)
- Lives cleanly inside the `屏蔽管理` `Surface-1` card (no raw underline input, no harsh full-bleed borders!):
- **Add Keyword Row**: Horizontal flex pill form (`gap: 8px`):
  - Rounded `Surface-2` input (`border-radius: 999px` or `10px`, `placeholder="添加屏蔽关键词或正则..."`)
  - Compact `正则` toggle pill (`Surface-2` chip that highlights when active)
  - Soft capsule `添加` button (`border-radius: 999px`, `height: 36px`, `Surface-2` or soft primary when input non-empty).
- **Blocked Keywords & Blocked UPs Display**:
  - Blocked keywords rendered as **wrapped horizontal `Surface-2` pill chips** (`border-radius: 999px`, `padding: 4px 8px 4px 12px`, `font-size: 12.5px`, subtle `正则` tag if regex, inline circular `×` remove button) — matching the North-Star Showcase mockup!
  - Blocked UPs rendered as compact `Surface-2` removable pills (`UP 名称 · UID` + `×`) or tidy inset rows inside the card when long.

---

### 4.6 Discovery, Feeds, Space & Inbox

#### `RankingPageView.vue` (`apps/web/src/pages/ranking/components/RankingPageView.vue`)
Matches the **Pad Ranking Showcase** North-Star Mockup:
- **Elevated `Surface-1` Sub-Bar**: `background: var(--surface-1)`, `border: 1px solid var(--border-subtle)`, `border-radius: var(--radius-lg)` (`16px`), `padding: 8px 12px`, `display: flex; align-items: center; justify-content: space-between; gap: 12px`.
  - Left: Horizontally scrollable board pills (`全站热门`, `每周必看`, `入站必刷`, subtle vertical hairline separator, `动画`, `音乐`, `游戏`, `知识`, `科技`...). Active pill uses `Surface-2` (`#1F2128` dark / `#FFFFFF` + `--shadow-sm` inside subtle track light) + `border-radius: 999px` + `--ink` semibold.
  - Right: **Soft capsule primary CTA `▷ 播放榜单`** (`border-radius: 999px`, `--cta-bg` `#EDEEF0` dark / `#181A1F` light, `height: 34px`, `padding: 0 16px`, `flex-shrink: 0`). On Phone (`<= 600px`), sub-bar wraps cleanly with full-width scroll strip and compact right-aligned capsule CTA in the subtitle row (NEVER a giant white brick!).
- **Subtitle Line**: `13px`, `color: var(--muted)`, `margin: 14px 0 12px` (`入站必刷 · 共 20 个视频`).
- **4-Column Responsive Grid** (Pad Landscape 4 cols, Desktop 4 cols, Narrow 2 cols, Phone 1 col horizontal): `gap: 24px 18px`, clean `VideoTile` with `12px` covers & tabular `01`–`20` rank numerals.

#### `HomePageView.vue` (`apps/web/src/pages/home/components/HomePageView.vue`)
- Clean pill category strip (`EditorialTabs` pill variant) when `showHomeCategories` is enabled; clean quick entry pill (`排行榜` if surfaced).
- Generous responsive video grid (`grid-template-columns: repeat(auto-fill, minmax(15.5rem, 1fr))` on desktop, `gap: 24px 18px`; clean compact horizontal rows on phone `<= 600px`).
- Pull-to-refresh & infinite scroll spinner styled softly in `--muted`.

#### `SearchPageView.vue` + `SearchUserCard.vue`
- **Hero Rounded Pill Search Bar**:
  - Centered (`max-width: 640px` when idle; compact full-width top bar when showing results), **`Surface-1` (Light with `--shadow-sm`) / `Surface-2` (Dark)** full capsule (`border-radius: 999px`, `height: 46px`, `padding: 0 8px 0 18px`, `border: 1px solid var(--border-subtle)`, focus `border-color: var(--border-strong)`).
  - Leading search icon (`--muted`), clear `×` circular pill button, inline submit capsule/icon.
  - Suggest dropdown floats on **`Surface-3`** (`border-radius: 14px`, `box-shadow: var(--shadow-md)`, `padding: 6px`, `8px` hover rows).
- **Discovery Blocks (Idle)**:
  - Search history & hot searches rendered as **wrapped `Surface-2` pill chips** (`border-radius: 999px`, `padding: 6px 14px`, `font-size: 13px`) inside clean section blocks.
- **Filter Strip (Results)**:
  - Compact `Surface-1` rounded filter bar (`border-radius: 12px`, `padding: 10px 14px`, `border: 1px solid var(--border-subtle)`) with `Surface-2` pill toggles for sort (`综合 / 最多播放 / 最新发布 / 最多弹幕`) & duration; `重置筛选` subtle ghost pill.
- **`SearchUserCard.vue`**:
  - Elevated `Surface-1` rounded card (`border-radius: 14px`, `padding: 14px 16px`, `border: 1px solid var(--border-subtle)`, hover `border-color: var(--border-strong)`), `48px` avatar, semibold name + tabular stats, soft capsule `关注` / `已关注` button.

#### `SpacePageView.vue` (`apps/web/src/pages/space/components/SpacePageView.vue`)
- **Creator Hero Banner Card**:
  - Elevated `Surface-1` rounded card (`border-radius: 16px`, `padding: 20px 24px`, `border: 1px solid var(--border-subtle)`, `box-shadow: var(--shadow-sm)` in light): `64px` avatar (`52px` mobile), creator name (`20px` semibold), 2-line bio (`--ink-secondary`), tabular stat pills (`粉丝 1.7万 · 关注 125 · 获赞 5.4万`), right-aligned soft capsule `关注` / `✓ 已关注` pill CTA.
- **Tabs & Within-Space Search**:
  - Pill primary tabs (`投稿`, `合集`, `动态`) + compact `Surface-2` rounded pill search input (`border-radius: 999px`, `width: 220px` desktop, full width mobile) — replacing the bare bottom-border search input!
- **Collections Grid (`合集`)**:
  - `12px` rounded covers with `inset 0 0 0 1px var(--border-inner)` hairline and crisp `共 N 集` pill badge (`6px` radius, `var(--media-badge-bg)`).

#### `FollowingPageView.vue` + `DynamicFeedCard.vue` + `DynamicFeedList.vue`
- **Creator Avatar Strip**:
  - Horizontal scroll row (`padding: 4px 0 12px`), `48px` circular avatars with `2px` calm `--cta-bg` ring ONLY on selected UP (replacing stark white wire ring), compact `--accent` (`#FB7299`) unread dot (`8px` with `2px solid var(--bg-canvas)` cutout ring) instead of raw white dot.
- **Dynamic Feed Cards (`DynamicFeedCard.vue`)**:
  - **CRITICAL FIX**: Stop dumping dynamic text and bright promo images onto flat `#141414`!
  - Wrap every Dynamic item inside a centered **`Surface-1` rounded card** (`max-width: 44rem; margin: 0 auto; background: var(--surface-1); border: 1px solid var(--border-subtle); border-radius: var(--radius-lg)` (`16px`), `padding: 16px 20px`, `box-shadow: var(--shadow-sm)` in light; `12px` vertical gap between cards).
  - Images inside a Dynamic card get `border-radius: 10px` and `1px solid var(--border-inner)` framing; embedded video cards sit inside a nested `Surface-2` `12px` rounded container; reposted origin blocks sit in a `Surface-2` `12px` rounded inset card.
  - Bottom action bar uses clean compact ghost pills (`赞`, `评论`, `转发`) with `--accent` icon when liked.

#### `MessagesPageView.vue` (`apps/web/src/pages/messages/components/MessagesPageView.vue`)
- **Tabs**: Sleek pill tabs (`回复我的`, `@我的`, `收到的赞`, `系统通知`) with compact tabular unread counts.
- **Grouped `Surface-1` Inbox Container**:
  - Wrap notification list inside a `Surface-1` `16px` rounded card (max-width `48rem` centered) with inset `border-bottom` hairlines between notifications (`padding: 14px 16px`, hover `background: var(--surface-2)`).
  - **Fix 320px Orphan Timestamp Wrap**: Header row uses `display: flex; align-items: baseline; justify-content: space-between; gap: 8px;` — left side shows semibold author + subtle muted action (`回复了你的评论`), right side shows compact non-wrapping timestamp (`40分钟前`, `flex-shrink: 0; font-size: 12px; color: var(--muted)`). Avatar `36px` (`32px` on 320px).
  - Quoted parent comment sits in a rounded `Surface-2` quote pill/box (`border-radius: 8px`, `padding: 8px 12px`, `font-size: 12.5px`, `color: var(--muted)`), replacing the fragile grey vertical bar.

---

### 4.7 Library (Favorites, History, Downloads), Plugins & Login

#### `FavoritesPageView.vue`, `CloudFavoritesView.vue`, `WatchLaterView.vue` + `favorites/index.vue`
- Top switcher (`本地收藏`, `云端收藏夹`, `稍后再看`) in sleek pill `EditorialTabs`.
- **Folder Toolbar**: Elevated `Surface-1` compact toolbar (`border-radius: 14px`, `padding: 10px 14px`, `border: 1px solid var(--border-subtle)`): left `UiSelect` folder pill + right action strip (`▷ 播放全部` soft capsule `.primary`, `加入队列` `Surface-2` pill, `⋯` circular `UiPopover`).
- Local search filter (when `>= 12` items): Rounded `Surface-2` pill input (`border-radius: 999px`) — zero bare underline input!
- Invalid videos in Cloud Favorites: Clean `Surface-2` placeholder card with muted `已失效` pill badge.

#### `HistoryPageView.vue`, `CloudHistoryView.vue` + `history/index.vue`
- **Removals (Mandatory Cleanup)**:
  1. **Hide duplicate mobile `<h1>观看历史</h1>`** on `<= 600px` / bottom-nav mode (AppShell already displays `历史`).
  2. **REMOVE fake client-side filter `.cloud-filter-bar` from `CloudHistoryView.vue`** (and clean up its dead UI wiring; Bilibili cloud history is cursor-paginated so client-only filtering misleads users).
- **Local History Filter**: Replace `.filter-field` bare bottom-border input in `HistoryPageView.vue` with a rounded `Surface-2` pill input (`border-radius: 999px`).
- **Date Group Headers (`今天`, `昨天`, `更早`)**: Calm `13px` semibold `--muted` section labels above clean `VideoTile` grids — remove full-width harsh `1px` underline cages below each date heading.

#### `DownloadsPageView.vue` (`apps/web/src/pages/downloads/components/DownloadsPageView.vue`)
- **ZERO Duplicate Mobile Header**: Hide `.header-title-group h1` (`离线缓存`) on `@media (max-width: 600px)` (and `.nav-mode-bottom`) because `AppShell.mobileTitle` already shows `离线缓存`!
- **Elevated `Surface-1` Storage Summary Card**:
  - `background: var(--surface-1)`, `border: 1px solid var(--border-subtle)`, `border-radius: var(--radius-lg)` (`16px`), `padding: 16px`, `box-shadow: var(--shadow-sm)` in light.
  - Top row: Storage readout (`已用 145.2 MB / 2 GB`, `tabular-nums`, `14px` semibold) left + `UiSelect` `上限 2 GB` `Surface-2` pill & `清空全部` subtle danger/ghost pill right.
  - Thick `6px` rounded pill progress bar (`.quota-bar-track` `background: var(--surface-2)`, fill `var(--cta-bg)` or `var(--danger)` when near limit).
- **Tabs & Grouped Download List**:
  - Pill tabs (`已完成 1`, `下载中 1`) + grouped `Surface-1` `16px` card containing download rows (`10px` rounded thumbnail, 2-line title, tabular status/size/progress, circular `Surface-2` pause/resume/delete icon buttons).

#### `Plugins` (`plugins/index.vue`, `plugin-detail/index.vue`, `PlayerPluginList.vue`, `PluginPanel.vue`)
- `plugins/index.vue`: Hide duplicate mobile `<h1>插件</h1>`, wrap installed plugins inside a **`Surface-1` `16px` grouped card** with inset row hairlines, pill `导入插件` CTA, subtle `Surface-2` version/status badges, and a clean `Surface-1` rounded card for GitHub repository subscription with rounded `Surface-2` input + capsule `订阅` CTA.
- `plugin-detail/index.vue`: Grouped `Surface-1` card for enable/node switches + rounded tonal action bar (`检查更新`, `锁定当前版本`, subtle danger pill `卸载插件`).
- `PluginPanel.vue`: Forward full v3 token list (Section 2.3) so all 5 DSP plugins (`dynamics`, `equalizer`, `pitch`, `reverb`, `separation`) automatically render with v3 switches, sliders, pills, and surfaces.

#### `LoginPageView.vue` (`apps/web/src/pages/login/components/LoginPageView.vue`)
- Centered **`Surface-1` `20px`-radius card** (`max-width: 24rem`, `padding: 32px 28px`, `border: 1px solid var(--border-subtle)`, `box-shadow: var(--shadow-md)`), crisp white `12px`-radius padded QR frame (`background: #FFFFFF; padding: 12px`) so QR codes scan reliably in dark mode too, calm instruction copy, soft capsule CTA, and clean muted `稍后登录` link.

---

## 5. Wave-by-Wave Execution Map for 4 Frontend Engineers (Zero File Overlap)

Every file belongs to **EXACTLY ONE** engineer in its Wave. Zero merge conflicts, zero duplicated ownership.

### Wave 1 — Foundation & Shared Primitives (2 Parallel Tracks — Must Land First)

| Track | Engineer | Exclusive File Ownership | Deliverables |
|---|---|---|---|
| **W1-A** | **Eng 1** (Design Tokens & UI Kit) | `packages/ui/src/tokens.css`<br>`packages/ui/src/styles.css`<br>`apps/web/src/components/ui/EditorialTabs.vue`<br>`apps/web/src/components/ui/UiPopover.vue`<br>`apps/web/src/components/ui/UiDrawer.vue`<br>`apps/web/src/components/ModalDialog.vue`<br>`apps/web/src/components/command/CommandPalette.vue`<br>`apps/web/src/components/PluginPanel.vue` | Complete v3 Obsidian/Porcelain token ladder, soft capsule buttons, rounded tonal inputs, modern switches/sliders/selects/segmented controls, `Surface-3` overlays, full plugin iframe token forwarding. |
| **W1-B** | **Eng 2** (AppShell, Frame & Media Primitives) | `apps/web/src/components/app-shell/AppShell.vue`<br>`apps/web/src/components/app-shell/PageFrame.vue`<br>`apps/web/src/components/media/VideoTile.vue`<br>`apps/web/src/components/media/MediaCover.vue`<br>`apps/web/src/components/media/VideoTileContextMenu.vue`<br>`apps/web/src/components/media/MiniPlayerBar.vue`<br>`apps/web/src/components/media/ImageGalleryLightbox.vue` | Active topbar pill nav + desktop brand mark, elevated `Surface-1` bottom nav, `12px` covers with inner hairlines & optically aligned `⋯` menus, elevated context menu/toast/mini-player/lightbox, `mediaTransition.ts` preserved. |

> **Wave 1 Gate**: Run `npm --prefix apps/web run check:ui-rules && npm --prefix apps/web test && npm --prefix apps/web run build` before branching/starting Wave 2.

---

### Wave 2 — Full-App Redesign (4 Parallel Frontend Engineers — Zero File Overlap)

| Engineer | Domain | Exclusive File Ownership | Key Mandates |
|---|---|---|---|
| **Eng A** | **Watch Page & Comments Studio** | `apps/web/src/pages/video-detail/components/VideoDetailView.vue`<br>`apps/web/src/components/video/VideoInteractBar.vue`<br>`apps/web/src/components/comments/CommentSection.vue`<br>`apps/web/src/components/comments/CommentItem.vue`<br>`apps/web/src/components/video/RelatedVideosList.vue`<br>`apps/web/src/components/video/WatchQueuePanel.vue`<br>`apps/web/src/components/video/FavoritePickerDialog.vue`<br>`apps/web/src/components/subtitles/SubtitleLyricsPanel.vue` | Elevated `Surface-1` right rail with SINGLE header (`评论 1.2k \| 相关与选集` + `按热度 / 按时间`); delete duplicate `评论 3200`, `只看 UP 主`, `筛选已加载评论`; unified creator + `--accent` active capsule strip; `Surface-1` description card + `#tag` pills; rounded pill composer; single-row comment footer. |
| **Eng B** | **Player & Live Streaming** | `apps/web/src/pages/player/components/PlayerView.vue`<br>`apps/web/src/components/player/AudioFocusStage.vue`<br>`apps/web/src/components/player/DanmakuComposer.vue`<br>`apps/web/src/components/player/DanmakuPanel.vue`<br>`apps/web/src/components/player/LoopPanel.vue`<br>`apps/web/src/components/player/MediaInfoPanel.vue`<br>`apps/web/src/components/player/PlayerQueuePanel.vue`<br>`apps/web/src/components/player/PracticeStudioPanel.vue`<br>`apps/web/src/components/player/ShortcutHelpDialog.vue`<br>`apps/web/src/components/player/SleepTimerPanel.vue`<br>`apps/web/src/pages/live/components/LivePageView.vue`<br>`apps/web/src/pages/live/components/LiveRoomView.vue` | Cleaner player HUD scrim & circular PiP button; **remove duplicate `扩展与工具` Hub heading**; Live Plaza `LIVE` pill badges with `--live` dot; Live Room auto-hide controls, soft capsule `关注` CTA, elevated `Surface-1` chat panel (zero 1px cages) + rounded pill chat composer. |
| **Eng C** | **Discovery, Feed, Space & Inbox** | `apps/web/src/pages/home/components/HomePageView.vue`<br>`apps/web/src/pages/ranking/components/RankingPageView.vue`<br>`apps/web/src/pages/search/components/SearchPageView.vue`<br>`apps/web/src/pages/search/components/SearchUserCard.vue`<br>`apps/web/src/pages/space/components/SpacePageView.vue`<br>`apps/web/src/pages/following/components/FollowingPageView.vue`<br>`apps/web/src/components/dynamic/DynamicFeedCard.vue`<br>`apps/web/src/components/dynamic/DynamicFeedList.vue`<br>`apps/web/src/pages/messages/components/MessagesPageView.vue` | Ranking `Surface-1` board strip + soft capsule `播放榜单` CTA; rounded pill search bar & `Surface-2` chips; Space `Surface-1` hero banner + pill search; `Surface-1` `16px` Dynamic feed cards; grouped `Surface-1` Messages card with clean non-orphan 320px timestamp alignment. |
| **Eng D** | **Settings, Library, Plugins & Auth** | `apps/web/src/pages/settings/components/SettingsPageView.vue`<br>`apps/web/src/pages/settings/components/BlocklistSettingsSection.vue`<br>`apps/web/src/pages/downloads/components/DownloadsPageView.vue`<br>`apps/web/src/pages/favorites/index.vue`<br>`apps/web/src/pages/favorites/components/FavoritesPageView.vue`<br>`apps/web/src/pages/favorites/components/CloudFavoritesView.vue`<br>`apps/web/src/pages/favorites/components/WatchLaterView.vue`<br>`apps/web/src/pages/history/index.vue`<br>`apps/web/src/pages/history/components/HistoryPageView.vue`<br>`apps/web/src/pages/history/components/CloudHistoryView.vue`<br>`apps/web/src/pages/history/hooks/useCloudHistoryPage.ts`<br>`apps/web/src/pages/login/components/LoginPageView.vue`<br>`apps/web/src/pages/plugins/index.vue`<br>`apps/web/src/pages/plugin-detail/index.vue`<br>`apps/web/src/components/PlayerPluginList.vue` | Grouped `Surface-1` Settings cards with labels above cards; Blocklist pill input + removable keyword pills; Downloads single mobile header + `Surface-1` quota card; **remove Cloud History client filter** & duplicate mobile `观看历史` `<h1>`; `Surface-1` Login QR card & grouped Plugins cards. |

---

### Wave 3 — Automated Gates, Unit Tests & Visual Acceptance Review

1. **Automated Gates (Mandatory Pass)**:
   - `npm --prefix apps/web run check:ui-rules` (verifies zero `box-sizing` leaks across app, UI kit, SDK, and all plugins)
   - `npm --prefix apps/web run check:architecture`
   - `npm --prefix apps/web test` (update any unit test snapshots/assertions affected by intentional removals: `只看 UP 主`, `筛选已加载评论`, `CloudHistoryView` filter, duplicate Hub label)
   - `npm --prefix apps/web run build` & `npm run build:plugins`
2. **Real-Device Visual Acceptance Capture**:
   - Capture live screenshots across **Desktop (1440px)**, **Android Pad Landscape (1280×800)**, and **Phone (320px & 390px)** in **BOTH Dark Obsidian and Light Porcelain** covering Watch, Ranking, Live Room & Plaza, Settings & Blocklist, Downloads, Following Dynamics, Messages, Search, Space, Favorites, History, and Login.
   - Grade EVERY screen against the [Hard Visual Acceptance Rubric](./ui-craft-skill.md#4-hard-visual-acceptance-rubric): **0 P0 failures and >= 90 / 100** before merging `sprint/14-ui-redesign-v3`.
