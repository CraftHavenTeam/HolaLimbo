import assert from 'node:assert/strict'
import {spawn} from 'node:child_process'
import {once} from 'node:events'
import {mkdtempSync,writeFileSync,readFileSync,copyFileSync,mkdirSync} from 'node:fs'
import {rm} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {resolve,join} from 'node:path'
import {createInterface} from 'node:readline'
import {createConnection} from 'node:net'
import {randomBytes} from 'node:crypto'

const dir=mkdtempSync(join(tmpdir(),'hola-managed-'))
const cfg=readFileSync('config.example.toml','utf8')
  .replace('java_host = ""','java_host = "HolaAPI.jar"')
  .replace('inventory_directory = ""','inventory_directory = "data"')
writeFileSync(join(dir,'config.toml'),cfg)
writeFileSync(join(dir,'secret'),randomBytes(32).toString('hex'))
mkdirSync(join(dir,'plugins'))
for(const name of ['HolaAPI','Welcome'])
  copyFileSync('dist/'+name+'.jar',join(dir,name==='Welcome'?'plugins':'',name+'.jar'))
const engine=spawn(resolve(process.argv[2]),['--worlds','secret'],{cwd:dir})
const exit=once(engine,'exit')
const timer=setTimeout(()=>engine.kill(),45000)
let stderr=''
engine.stderr.on('data',buf=>stderr+=buf)
const lines=createInterface({input:engine.stdout})[Symbol.asyncIterator]()
async function command(line) {
  engine.stdin.write(line+'\n')
  const {value}=await lines.next()
  assert(value?.startsWith('HOLA/1 '),stderr)
  return value.slice(7)
}
async function create(name){
  const result=await command('create '+name)
  assert.match(result,/^created [0-9]+$/)
  return Number(result.split(' ')[1])
}
async function probe(port){
  const socket=createConnection(port,'127.0.0.1')
  try { await once(socket,'connect') } finally { socket.destroy() }
}
try{
  assert.equal(await command('create ../bad'),'invalid')
  const a=await create('alpha'),b=await create('beta')
  assert.notEqual(a,b)
  assert.equal(await command('create alpha'),'invalid')
  await probe(a)
  assert.equal(await command('remove alpha'),'removed')
  await assert.rejects(probe(a),{code:'ECONNREFUSED'})
  await probe(b)
  await create('alpha')
  assert.equal(await command('remove beta'),'removed')
  assert.equal(await command('remove alpha'),'removed')
  engine.stdin.end()
  assert.equal((await exit)[0],0,stderr)
  assert.equal(stderr.split('Loaded example.Welcome').length,2,stderr)
  console.log('OK managed worlds, port cleanup and one shared Java host')
} finally {
  clearTimeout(timer)
  engine.kill()
  await exit
  await rm(dir,{recursive:true,maxRetries:10,retryDelay:150})
}
