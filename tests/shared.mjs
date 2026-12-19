import {spawn} from 'node:child_process'
import {rm} from 'node:fs/promises'
import {once} from 'node:events'
import {createConnection} from 'node:net'
import {mkdtempSync,readFileSync,writeFileSync,mkdirSync,copyFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {resolve,join} from 'node:path'
import assert from 'node:assert/strict'

const dir=mkdtempSync(join(tmpdir(),'hola-shared-'))
const base=readFileSync(new URL('../config.example.toml',import.meta.url),'utf8').split('[limbo]')[0].replace('25566','0')
mkdirSync(join(dir,'plugins'))
const java=process.argv.includes('--java')
if(java)copyFileSync('dist/Welcome.jar',join(dir,'plugins/Welcome.jar'))
writeFileSync(join(dir,'config.toml'),base+`
[limbo]
plugins=true
${java?'java_host='+JSON.stringify(resolve('dist/HolaAPI.jar')):''}
inventory_directory="inventories"
codecs={"47/31"="f32 varint varint","47/1"="string"}
chunks_per_second=20
`)
writeFileSync(join(dir,'plugins/edit.rhai'),`
fn on_decode(name,p,data){if data == "1 [\\"hi\\"]" {return "encode:31 [0.5,4,20]";} ""}
fn on_command(player,p,cmd) {
 if cmd=="save" {return \`give:{"slot":37,"item":"stone","count":3,"name":"Welcome","lore":["Hola"]}\`;}
 if cmd=="edit" {return ["set_block:1 0 0 stone","set_light:1 0 0 2 9","set_biome:1 0 0 5"];}
 if cmd=="undo" {return "reset_chunk:1 0 0";}
 ""
}
`)
const exe=resolve(process.argv[2])
const clients=[]
let proc,exit,port
async function start(){
 proc=spawn(exe,[],{cwd:dir,stdio:['ignore','pipe','inherit']})
 exit=once(proc,'exit')
 const [ready]=await Promise.race([once(proc.stdout,'data'),exit.then(()=>{throw Error('Startup failed')})])
 port=Number(ready.toString().match(/127\.0\.0\.1:(\d+)/)[1])
}
async function stop(){
 for(const socket of clients.splice(0))socket.destroy()
 proc.kill()
 await exit
}
async function connect(name){
 const socket=createConnection(port,'127.0.0.1')
 clients.push(socket)
 socket.setTimeout(10000,()=>socket.destroy(Error('timeout')))
 socket.write(Buffer.from([7,0,47,1,97,port>>8,port&255,2,name.length+2,0,name.length,...Buffer.from(name)]))
 const source=socket.iterator({destroyOnReturn:false})
 let buf=Buffer.alloc(0)
 async function take(n){
  while(buf.length<n){const r=await source.next();assert(!r.done);buf=Buffer.concat([buf,r.value])}
  const v=buf.subarray(0,n);buf=buf.subarray(n);return v
 }
 async function next(id){
  for(;;){
   let b,n=0,k=0
   do{b=(await take(1))[0];n|=(b&127)<<k;k+=7}while(b&128)
   const data=await take(n)
   if(data[0]===0)socket.write(Buffer.from([data.length,...data]))
   if(data[0]===id)return data.subarray(1)
  }
 }
 function cmd(s){socket.write(Buffer.from([s.length+2,1,s.length,...Buffer.from(s)]))}
 async function chunk(edited){
  // Block, light and biome edits can produce separate snapshots.
  let b=await next(33)
  for(let i=0;i<3&&b[b.length-256]!== (edited?5:1);i++)b=await next(33)
  assert.equal(b.readUInt16LE(15),edited?16:0)
  assert.equal(b[13+8192],edited?0x90:0)
  assert.equal(b[13+8192+2048],edited?0x2f:255)
  assert.equal(b[b.length-256],edited?5:1)
 }
 return {cmd,chunk,next}
}
try{
 await start()
 const a=await connect('Alice'),b=await connect('Ben')
 await a.chunk(false);await b.chunk(false)
 a.cmd('/edit')
 await a.chunk(true);await b.chunk(true)
 const c=await connect('Charlie')
 await c.chunk(true)
 b.cmd('/undo')
 await a.chunk(false);await b.chunk(false);await c.chunk(false)
 c.cmd('/save')
 assert((await c.next(47)).includes('Welcome'))
 await stop()
 await start()
 const d=await connect('Charlie')
 const item=await d.next(47)
 assert(item.includes('Welcome')&&item.includes('Hola'))
 d.cmd('hi')
 assert.equal((await d.next(31)).readFloatBE(),0.5)
 if(java){
  const e=await connect('JavaTester')
  await e.next(2) // Login success also uses packet ID 2
  await e.next(2) // Configured server welcome
  const welcome=await e.next(2)
  assert(welcome.includes('Welcome, JavaTester! World standalone'),welcome.toString())
  e.cmd('/hello')
  let response=await e.next(2)
  for(let i=0;i<4&&!response.includes('Hello from Java');i++)response=await e.next(2)
  assert(response.includes('Hello from Java on protocol 47'))
  assert.equal((await e.next(31)).readFloatBE(),0.5)
  console.log('OK Java plugin and Rhai coexistence')
 }
 console.log('OK persistent item and custom packet codec')
 console.log('OK shared edits, cache isolation, light nibbles, biomes and reset')
}finally{await stop();await rm(dir,{recursive:true,maxRetries:10,retryDelay:150})}
