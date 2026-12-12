const requiredSelectors = ['*', '*::before', '*::after', '::backdrop', '::file-selector-button', '::-webkit-slider-thumb', '::-webkit-slider-runnable-track', '::-moz-range-thumb', '::-moz-range-track', '::-moz-range-progress']

export function auditBoxModel(source, { canonical = false } = {}) {
  const text = source.replace(/\/\*[\s\S]*?\*\//g, ''), failures = []
  const declarations = [...text.matchAll(/\bbox-sizing\s*:\s*([^;}]+)/gi)]
  if (canonical) {
    if (declarations.some(match => !/^border-box\s*!important\s*$/i.test(match[1].trim()))) failures.push('The shared reset must enforce border-box !important')
    const selectors = new Set()
    for (const rule of text.matchAll(/([^{}]+)\{([^{}]*)\}/g)) if (/\bbox-sizing\s*:\s*border-box\s*!important\s*;?/i.test(rule[2])) for (const selector of rule[1].split(',')) selectors.add(selector.trim())
    for (const selector of requiredSelectors) if (!selectors.has(selector)) failures.push(`Missing global border-box reset for ${selector}`)
  } else if (declarations.length || /\bboxSizing\s*(?::|=(?!=|>))|["'`](?:box-sizing|boxSizing)["'`]\s*(?::|=(?!=))|\.(?:setProperty|removeProperty)\s*\(\s*["'`]box-sizing["'`]|\[\s*["'`](?:boxSizing|box-sizing)["'`]\s*\]\s*=(?!=)/i.test(text)) {
    failures.push('Box-model declarations and assignments belong only in packages/ui/src/styles.css; components and plugins must not override them')
  }
  if (/\ball\s*:[^;}]*!important/i.test(text)) failures.push('An important all reset can bypass the global border-box policy')
  return failures
}
