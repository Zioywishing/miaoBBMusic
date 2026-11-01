import { spawn } from 'node:child_process'
import { fileURLToPath } from 'node:url'
const root=fileURLToPath(new URL('../',import.meta.url)),profile=process.env.MIAOBB_NATIVE_PROFILE??(process.argv.includes('--release')?'release':'debug')
const child=spawn('cargo',['build','-p','miaobb-native-host',...(profile==='release'?['--release']:[])],{cwd:root,stdio:'inherit'})
const code=await new Promise(resolve=>{child.once('exit',resolve);child.once('error',()=>resolve(1))});process.exitCode=code??1
