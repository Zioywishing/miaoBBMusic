import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtemp, writeFile, chmod, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { NativeSidecarHost } from '../src/native-sidecar.mjs'

async function fixture(timeout = 1000) {
  const directory = await mkdtemp(join(tmpdir(), 'miaobb-sidecar-'))
  const path = join(directory, 'host')
  await writeFile(path, `#!/usr/bin/env node
const readline = require('node:readline');
readline.createInterface({input:process.stdin}).on('line',line=>{
 const request=JSON.parse(line);
 if(request.method==='silent')return;
 if(request.method==='invalid-envelope'){process.stdout.write('null\\n');return;}
 setTimeout(()=>process.stdout.write(JSON.stringify({requestId:request.requestId,protocolVersion:request.method==='wrong-version'?1:request.protocolVersion,resultJson:request.method==='invalid-result'?'{':JSON.stringify({method:request.method})})+'\\n'),request.method==='slow'?100:1);
});
`)
  await chmod(path, 0o755)
  const host = new NativeSidecarHost({ binaryPath: path, dataDirectory: directory, requestTimeoutMs: timeout })
  return { host, cleanup: async () => { host.close(); await rm(directory, { recursive: true, force: true }) } }
}
test('correlates out-of-order responses and both protocol versions', async () => {
  const { host, cleanup } = await fixture()
  try {
    const slow = host.request('slow', {}, 2)
    assert.deepEqual(await host.request('fast', {}, 1), { method: 'fast' })
    assert.deepEqual(await slow, { method: 'slow' })
    await assert.rejects(host.request('wrong-version', {}, 2), /PROTOCOL_MISMATCH/)
    await assert.rejects(host.request('invalid-result', {}, 2), /INVALID_NATIVE_RESPONSE/)
  } finally { await cleanup() }
})
test('times out lost or malformed replies and rejects all requests on close', async () => {
  const { host, cleanup } = await fixture(150)
  try {
    await assert.rejects(host.request('silent', {}, 2), /NATIVE_REQUEST_TIMEOUT/)
    await assert.rejects(host.request('invalid-envelope', {}, 2), /NATIVE_REQUEST_TIMEOUT/)
    const pending = host.request('silent', {}, 2)
    const rejected = assert.rejects(pending, /NATIVE_HOST_CLOSED/)
    host.close()
    await rejected
    await assert.rejects(host.request('fast', {}, 2), /NATIVE_HOST_CLOSED/)
  } finally { await cleanup() }
})
