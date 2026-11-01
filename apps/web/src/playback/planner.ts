import type { ProcessingNodeSelection, ProcessingGraphEdge } from '@contracts/player'
import type { PluginPlan } from '@plugin-sdk'
export type PlannedSelection = { selection: ProcessingNodeSelection; plan: PluginPlan }

/** Stable topological order: user activation/list order breaks ties, declarations are hard constraints. */
export function orderPlans(items: PlannedSelection[]): PlannedSelection[] {
  const outgoing = items.map(() => new Set<number>()), indegree = items.map(() => 0)
  const add = (a: number, b: number) => { if (a !== b && !outgoing[a]!.has(b)) { outgoing[a]!.add(b); indegree[b]!++ } }
  for (let a = 0; a < items.length; a++) for (let b = 0; b < items.length; b++) {
    const x = items[a]!, y = items[b]!, order = x.plan.order, other = y.plan.order
    if (order?.stage !== undefined && other?.stage !== undefined && order.stage < other.stage) add(a, b)
    if (order?.before?.includes(y.selection.pluginId) || other?.after?.includes(x.selection.pluginId)) add(a, b)
  }
  const result: PlannedSelection[] = [], done = new Set<number>()
  while (result.length < items.length) {
    const next = items.findIndex((_, i) => !done.has(i) && indegree[i] === 0)
    if (next < 0) throw Error(`PLUGIN_ORDER_CONFLICT:${items.filter((_, i) => !done.has(i)).map(i => i.selection.pluginId).join(',')}`)
    done.add(next); result.push(items[next]!); for (const to of outgoing[next]!) indegree[to]!--
  }
  return result
}
export function compilePlans(items: PlannedSelection[]) {
  const ordered = orderPlans(items), nodes: { selection: ProcessingNodeSelection; owner?: string; defaults: Record<string, number> }[] = [], edges: ProcessingGraphEdge[] = []
  const current = { audio: { node: '$source', port: 0 }, video: { node: '$source', port: 1 } }
  for (const { selection, plan } of ordered) {
    const owner = selection.instanceId!, ids = new Set(plan.nodes.map(n => n.id))
    if (ids.size !== plan.nodes.length || plan.nodes.some(n => !n.id || n.id.startsWith('$') || n.id.includes('/'))) throw Error('PLUGIN_PLAN_DUPLICATE_NODE')
    const endpoint = (p: { node: string; port: number }) => { if (!ids.has(p.node)) throw Error('PLUGIN_PLAN_FOREIGN_NODE'); return { node: `${owner}/${p.node}`, port: p.port } }
    for (const n of plan.nodes) nodes.push({ owner:n.host&&n.inheritParameters!==true?undefined:owner, defaults: n.parameters ?? {}, selection: { pluginId: n.host ? '$host' : selection.pluginId, nodeId: n.nodeId, instanceId: `${owner}/${n.id}`, configuration: { ...selection.configuration, ...n.configuration }, parameters: { ...n.parameters, ...(n.host&&n.inheritParameters!==true?{}:selection.parameters) } } })
    for (const e of plan.edges) edges.push({ from: endpoint(e.from), to: endpoint(e.to) })
    for (const p of plan.inputs) edges.push({ from: { ...current[p.kind] }, to: endpoint(p.to) })
    const seen = new Set<string>()
    for (const p of plan.outputs) { if (seen.has(p.kind)) throw Error('PLUGIN_PLAN_DUPLICATE_OUTPUT'); seen.add(p.kind); current[p.kind] = endpoint(p.from) }
  }
  edges.push({ from: current.audio, to: { node: '$audioOutput', port: 0 } }, { from: current.video, to: { node: '$videoOutput', port: 0 } })
  return { nodes, edges, selections: ordered.map(i => i.selection) }
}
