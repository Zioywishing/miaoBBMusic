import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { auditBoxModel } from '../ui-box-model.mjs'
import { auditScopedGlobalRoot } from '../check-ui-rules.mjs'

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
