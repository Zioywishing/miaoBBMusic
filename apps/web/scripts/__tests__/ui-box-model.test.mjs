import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { auditBoxModel } from '../ui-box-model.mjs'
import {
  auditExplicitScrollSurfaces,
  auditOpaqueNegativePseudoCurtain,
  auditRawScrollIntoView,
  auditScopedGlobalRoot,
} from '../check-ui-rules.mjs'

const reset = readFileSync(new URL('../../../../packages/ui/src/styles.css', import.meta.url), 'utf8')
test('the shipped reset covers elements, generated boxes and native control boxes', () => { assert.deepEqual(auditBoxModel(reset, { canonical: true }), []) })
test('rejects CSS, inline Vue styles and imperative box-model exceptions', () => {
  for (const source of ['.field{box-sizing:content-box}', '.field{box-sizing:border-box}', '.field{box-sizing:inherit}', '.field{box-sizing:var(--model)}', '<div :style="{boxSizing: \'content-box\'}"/>', "element.style.boxSizing = 'content-box'", "element.style['boxSizing'] = 'content-box'", "element.style.setProperty('box-sizing', 'content-box')", "const css = {'box-sizing':'content-box'}", '.field{all:initial!important}']) assert.ok(auditBoxModel(source).length, source)
})
test('rejects missing pseudo-element coverage and a weakened global reset', () => { assert.ok(auditBoxModel(reset.replace('*::after', '*::before'), { canonical: true }).length); assert.ok(auditBoxModel(reset.replaceAll('!important', ''), { canonical: true }).length) })
test('normal sizing and computed-style inspection remain allowed', () => { assert.deepEqual(auditBoxModel('.field{width:100%;padding:1rem;border:1px solid} const model = getComputedStyle(field).boxSizing; if (model.boxSizing === "border-box") {}'), []) })

test('rejects :global(:root) and :global(html) selectors in scoped Vue/CSS styles', () => {
  for (const source of [
    ':global(:root[data-appearance="dark"]) .foo { background: #111; }',
    ':global( :root[data-appearance="system"] ) .bar { color: #fff; }',
    ':global(html.dark) .bar { background: #222; }',
    ':global(html[data-appearance="dark"]) .baz { border-color: #333; }',
  ]) {
    assert.ok(auditScopedGlobalRoot(source).length > 0, source)
  }
})

test('allows bare :root[data-appearance=...] and ordinary :global(.class) selectors', () => {
  for (const source of [
    ':root[data-appearance="dark"] .foo { background: var(--surface-3); }',
    '@media (prefers-color-scheme: dark) { :root[data-appearance="system"] .bar { background: var(--surface-2); } }',
    ':global(.modal-backdrop) { opacity: 0.5; }',
    ':global(dialog.shortcut-help-dialog) { width: calc(100% - 1.5rem); }',
    '/* avoid :global(:root) in comments */ .foo { color: var(--ink); }',
  ]) {
    assert.deepEqual(auditScopedGlobalRoot(source), [], source)
  }
})

test('auditRawScrollIntoView rejects raw and optional-chained .scrollIntoView() calls', () => {
  for (const source of [
    'el.scrollIntoView({ block: "nearest" })',
    'activeEl?.scrollIntoView?.({ block: "nearest" })',
    'activeEl?.scrollIntoView({ inline: "center" })',
    'activeEl.scrollIntoView?.()',
    'const url = "https://bilibili.com"; el.scrollIntoView()',
    '<template><button @click="target.scrollIntoView()">go</button></template>',
  ]) {
    assert.ok(auditRawScrollIntoView(source).length > 0, source)
  }
})

test('auditRawScrollIntoView ignores comments and allows scrollSurface helpers', () => {
  for (const source of [
    '// never call el.scrollIntoView({ block: "nearest" })',
    '/* old: activeEl?.scrollIntoView?.() */',
    '<!-- el.scrollIntoView() -->',
    'scrollElementWithinContainer(el, listEl, { block: "nearest" })',
    'scrollElementIntoClosestSurface(el, { inline: "center" })',
  ]) {
    assert.deepEqual(auditRawScrollIntoView(source), [], source)
  }
})

test('auditOpaqueNegativePseudoCurtain rejects opaque pseudo-elements with negative top/bottom/inset', () => {
  for (const source of [
    '.media-sticky-shell::before { content: ""; position: absolute; top: -1.75rem; height: 2.5rem; background: var(--bg-canvas, var(--surface)); }',
    '.sticky-foot::after { content: ""; position: absolute; bottom: -12px; background-color: #fff; }',
    '.curtain:before { content: ""; position: absolute; inset: -1rem 0 0 0; background: var(--surface-1); }',
    '@media (min-width: 900px) { .bar::before { top: calc(-1.5rem); background: rgba(14, 15, 18, 0.9); } }',
    '<template><div class="box" /></template><style scoped>.box::after { inset-block-start: -.5rem; background: #000 !important; }</style>',
  ]) {
    assert.ok(auditOpaqueNegativePseudoCurtain(source).length > 0, source)
  }
})

test('auditOpaqueNegativePseudoCurtain allows transparent touch targets and non-negative opaque pseudo-elements', () => {
  for (const source of [
    '.tile-menu-btn::after { content: ""; position: absolute; inset: -0.3125rem; }',
    '.stat-trigger::after { content: ""; position: absolute; inset: -.5rem 0; background: transparent; }',
    '.hit-area::before { content: ""; position: absolute; top: -0.5rem; background: none; }',
    '.hit-area::after { content: ""; position: absolute; bottom: -0.5rem; background-color: rgba(0, 0, 0, 0); }',
    '.divider::before { content: ""; position: absolute; top: calc(50% - 1px); height: 1px; background: var(--line); }',
    '.side-indicator::before { content: ""; position: absolute; top: 0; left: -4px; background: var(--accent); }',
    '/* .old::before { top: -1.75rem; background: var(--surface); } */',
  ]) {
    assert.deepEqual(auditOpaqueNegativePseudoCurtain(source), [], source)
  }
})

test('auditExplicitScrollSurfaces rejects Vue SFCs with scrollable styles missing matching data-scroll-surface', () => {
  for (const source of [
    '<template><div class="list" /></template><style scoped>.list { overflow-y: auto; }</style>',
    '<template><div class="rail" /></template><style scoped>.rail { overflow-x: scroll; }</style>',
    '<template><div class="frame" /></template><style scoped>.frame { overflow: auto; }</style>',
    '<template><div class="list" data-scroll-surface="x" /></template><style scoped>.list { overflow-y: auto; }</style>',
    '<template><div class="rail" data-scroll-surface="y" /></template><style scoped>.rail { overflow-x: auto; }</style>',
    '<template><div class="list" data-scroll-surface="y" /><div class="rail" /></template><style scoped>.list { overflow-y: auto; } .rail { overflow-x: auto; }</style>',
    '<template><div class="list" data-scroll-surface="yes" /></template><style scoped>.list { overflow-y: auto; }</style>',
    '<template><!-- <div data-scroll-surface="y" /> --><div class="list" /></template><style scoped>.list { overflow-y: auto; }</style>',
  ]) {
    assert.ok(auditExplicitScrollSurfaces(source).length > 0, source)
  }
})

test('auditExplicitScrollSurfaces allows properly annotated surfaces, nested templates, textarea, and non-scrolling rules', () => {
  for (const source of [
    '<template><div class="list" data-scroll-surface="y" /></template><style scoped>.list { overflow-y: auto; overflow-x: clip; }</style>',
    '<template><div class="rail" data-scroll-surface="x" /></template><style scoped>.rail { overflow-x: auto; }</style>',
    '<template><div class="frame" data-scroll-surface="both" /></template><style scoped>.frame { overflow: auto; }</style>',
    '<template><div class="frame" data-scroll-surface="y" /></template><style scoped>.frame { overflow: auto; }</style>',
    '<template><Modal><template #header>Hi</template><div class="body" data-scroll-surface="y" /></Modal></template><style scoped>.body { overflow-y: auto; }</style>',
    '<template><div class="box" :data-scroll-surface="expanded ? \'y\' : undefined" /></template><style scoped>.box { overflow-y: auto; }</style>',
    '<template><div class="box" :data-scroll-surface="scrollAxis" /></template><style scoped>.box { overflow-y: auto; }</style>',
    '<template><textarea class="input" /></template><style scoped>textarea.input { overflow-y: auto; }</style>',
    '<template><m-select class="picker" /></template><style scoped>.picker :deep(.ui-select-menu) { overflow-y: auto; }</style>',
    '<template><div class="clipped" /></template><style scoped>.clipped { overflow: hidden; overflow-x: clip; /* overflow-y: auto; */ }</style>',
  ]) {
    assert.deepEqual(auditExplicitScrollSurfaces(source), [], source)
  }
})
