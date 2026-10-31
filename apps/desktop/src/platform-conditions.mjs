import { execFile, spawn } from 'node:child_process'
import { promisify } from 'node:util'
const execute = promisify(execFile)
export async function linuxNetwork() {
  const property = name => execute('busctl', ['--system', 'get-property', 'org.freedesktop.NetworkManager', '/org/freedesktop/NetworkManager', 'org.freedesktop.NetworkManager', name], { timeout: 1500, maxBuffer: 1024 })
  try {
    const [metered, connectivity] = await Promise.all([property('Metered'), property('Connectivity')])
    return { connected: /^u 4\s*$/.test(connectivity.stdout), unmetered: /^u (2|4)\s*$/.test(metered.stdout) }
  } catch { return { connected: null, unmetered: null } }
}
export async function linuxUnmetered() { return (await linuxNetwork()).unmetered === true }
export function observePlatformConditions(host, powerMonitor) {
  let stopped = false, probing = false, refreshAgain = false, idleTimer, previous
  let network = { connected: null, unmetered: null }
  const publish = () => {
    if (stopped) return
    clearTimeout(idleTimer)
    const idleSeconds = powerMonitor.getSystemIdleTime()
    const conditions = { ...network, charging: !powerMonitor.isOnBatteryPower(), idle: idleSeconds >= 60, interactive: powerMonitor.getSystemIdleState(60) !== 'locked', backgroundAllowed: true }
    const encoded = JSON.stringify(conditions)
    if (encoded !== previous) { previous = encoded; host.setConditions(conditions) }
    // Idle time has no change signal: one condition deadline, not a permanent
    // per-second platform heartbeat. Activity is re-evaluated at that deadline.
    idleTimer = setTimeout(publish, idleSeconds < 60 ? Math.max(1000, (60 - idleSeconds) * 1000) : 60000)
  }
  const refresh = async () => {
    if (stopped) return
    if (probing) { refreshAgain = true; return }
    probing = true
    do { refreshAgain = false; network = process.platform === 'linux' ? await linuxNetwork() : network; publish() } while (refreshAgain && !stopped)
    probing = false
  }
  const events = ['on-battery', 'on-ac', 'resume', 'suspend', 'lock-screen', 'unlock-screen']
  for (const event of events) powerMonitor.on(event, publish)
  const monitor = process.platform === 'linux' ? spawn('dbus-monitor', ['--system', "type='signal',sender='org.freedesktop.NetworkManager'"], { stdio: ['ignore', 'pipe', 'ignore'] }) : undefined
  monitor?.stdout.on('data', () => { void refresh() })
  monitor?.on('error', () => {})
  void refresh(); publish()
  return () => { stopped = true; clearTimeout(idleTimer); for (const event of events) powerMonitor.removeListener(event, publish); monitor?.kill() }
}
