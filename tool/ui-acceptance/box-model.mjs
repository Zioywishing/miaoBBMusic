// Check actual computed styles in every live document and owned Shadow Root.
export async function auditRenderedBoxModel(page) {
  const reports = []
  for (const frame of page.frames()) {
    if (frame.isDetached()) continue
    let report
    try {
      report = await frame.evaluate(() => {
        const failures = [], totals = { elements: 0, generatedBoxes: 0 }
        const check = (element, pseudo = null) => {
          const style = getComputedStyle(element, pseudo)
          if (pseudo && (!style.boxSizing || style.display === 'none')) return
          if (pseudo === '::before' || pseudo === '::after') if (['none', 'normal', ''].includes(style.content)) return
          if (pseudo) totals.generatedBoxes++; else totals.elements++
          if (style.boxSizing !== 'border-box') failures.push(`${element.localName}${element.id ? '#' + element.id : ''}${pseudo ?? ''}: ${style.boxSizing || '(unset)'}`)
        }
        const visit = root => {
          for (const element of root.querySelectorAll('*')) {
            check(element); check(element, '::before'); check(element, '::after')
            if (element.matches('dialog[open]')) check(element, '::backdrop')
            if (element.matches('input[type=range]')) { check(element, '::-webkit-slider-thumb'); check(element, '::-webkit-slider-runnable-track') }
            if (element.shadowRoot) visit(element.shadowRoot)
          }
        }
        visit(document)
        return { ...totals, failures }
      })
    } catch (error) { if (frame.isDetached()) continue; throw error }
    if (report.failures.length) throw Error(`Non-border-box UI in ${frame.url()}: ${report.failures.slice(0, 20).join(', ')}`)
    reports.push(report)
  }
  return { documents: reports.length, elements: reports.reduce((sum, item) => sum + item.elements, 0), generatedBoxes: reports.reduce((sum, item) => sum + item.generatedBoxes, 0), failures: 0 }
}
