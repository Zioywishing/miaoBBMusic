import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
const execute = promisify(execFile)

export async function linuxUnmetered() {
  try {
    const property = name => execute('busctl', ['--system', 'get-property', 'org.freedesktop.NetworkManager', '/org/freedesktop/NetworkManager', 'org.freedesktop.NetworkManager', name], { timeout: 1500, maxBuffer: 1024 })
    const [metered, connected] = await Promise.all([property('Metered'), property('Connectivity')])
    // NetworkManager NO or GUESS_NO, and FULL connectivity. Unknown remains blocked.
    return /^u (2|4)\s*$/.test(metered.stdout) && /^u 4\s*$/.test(connected.stdout)
  } catch { return false }
}
export function observePlatformConditions(host, powerMonitor) {
  let stopped = false, probing = false, unmetered = false, expires = 0
  const publish = () => {
    if (stopped) return
    const state = powerMonitor.getSystemIdleState(60)
    host.setConditions(!powerMonitor.isOnBatteryPower(), unmetered && Date.now() < expires, state === 'idle' || state === 'locked')
  }
  const refresh = async () => {
    if (stopped || probing) return
    probing = true
    unmetered = process.platform === 'linux' && await linuxUnmetered()
    expires = Date.now() + 20000; probing = false
    publish()
  }
  void refresh(); publish()
  const clock = setInterval(publish, 1000), network = setInterval(() => void refresh(), 10000)
  return () => { stopped = true; clearInterval(clock); clearInterval(network) }
}
