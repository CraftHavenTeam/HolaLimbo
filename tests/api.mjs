import {spawn} from 'node:child_process'
import {once} from 'node:events'
import {createConnection} from 'node:net'
import {mkdtempSync,readFileSync,writeFileSync,rmSync,mkdirSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {resolve,join} from 'node:path'
import {gzipSync} from 'node:zlib'
import {createInterface} from 'node:readline'
import assert from 'node:assert/strict'

const dir=mkdtempSync(join(tmpdir(),'hola-api-'))
const write=(file,data)=>writeFileSync(join(dir,file),data)
const text=s=>[0,s.length,...Buffer.from(s)]
const tag=(id,s)=>[id,...text(s)]
const i=n=>[n>>>24,n>>>16,n>>>8,n&255]
const point=(name,n)=>[...tag(9,name),3,...i(3),...i(n),...i(n),...i(n)]
write('old.schematic',gzipSync(Buffer.from([10,0,0,
  ...['Width','Height','Length'].flatMap(k=>[...tag(2,k),0,k==='Width'?2:1]),
  ...tag(7,'Blocks'),...i(2),1,54,...tag(7,'Data'),...i(2),0,0,
  ...tag(9,'TileEntities'),10,...i(1),...tag(8,'id'),...text('Chest'),
  ...tag(3,'x'),...i(1),...tag(3,'y'),...i(0),...tag(3,'z'),...i(0),
  ...tag(9,'Items'),10,...i(1),...tag(1,'Slot'),0,...tag(8,'id'),...text('minecraft:stone'),
  ...tag(1,'Count'),4,0,0,0])))
write('new.nbt',gzipSync(Buffer.from([10,0,0,...point('size',1),
  ...tag(9,'palette'),10,...i(1),...tag(8,'Name'),...text('minecraft:glass'),0,
  ...tag(9,'blocks'),10,...i(1),...point('pos',0),...tag(3,'state'),...i(0),0,0])))
write('logo.map',Buffer.alloc(16384,5))
mkdirSync(join(dir,'plugins'))
write('plugins/api.rhai',`
fn on_spawn(name,p,id){if state_id(p,"stone")!=16 || item_id(p,"stone")!=1 || block_at(0,0,0)=="minecraft:air" {return "kick:Missing data";} ["xp:0.5 4 20","time:6000","slot:37 stone 3","map:logo","abilities:7 0.05 0.1","block:1 2 3 stone"]}
fn on_chat(name,p,msg){"chat:received "+msg}
fn on_move(name,p,coords){"chat:moved "+coords}
fn on_command(name,p,cmd){if cmd=="show"{return "preview:1 0 0";} ""}
fn on_login(name,p,id){if name=="Reject" {return "kick:Denied";} ""}
`)
const base=readFileSync(new URL('../config.example.toml',import.meta.url),'utf8').split('[limbo]')[0].replace('25566','0')
for(const [file,dimension] of [['old.schematic','overworld'],['new.nbt','the_nether']]){
  write(file+'.toml',base+`
[limbo]
json_logs=true
plugins=true
maps={logo="logo.map"}
dimension="${dimension}"
schematic="${file}"
game_mode=2
on_spawn=["weather:rain"]
`)
}
const server=spawn(resolve(process.argv[2]),['old.schematic.toml','new.nbt.toml'],{cwd:dir,stdio:['ignore','pipe','inherit']})
const exit=once(server,'exit')
async function check(port,n,name){
  const s=createConnection(port,'127.0.0.1')
  s.setTimeout(5000,()=>s.destroy(Error('timeout')))
  const iter=s.iterator({destroyOnReturn:false})
  let buf=Buffer.alloc(0)
  async function take(n){
    while(buf.length<n){const b=await iter.next();assert(!b.done);buf=Buffer.concat([buf,b.value])}
    const out=buf.subarray(0,n);buf=buf.subarray(n);return out
  }
  async function packet(id){
    let size=0,b,k=0
    do{b=(await take(1))[0];size|=(b&127)<<k;k+=7}while(b&128)
    const body=await take(size)
    assert.equal(body[0],id)
    return body.subarray(1)
  }
  try{
    s.write(Buffer.from([7,0,47,1,97,port>>8,port&255,2,name.length+2,0,name.length,...Buffer.from(name)]))
    if(name==='Reject'){assert((await packet(0)).includes('Denied'));return}
    await packet(2)
    const world=await packet(1)
    assert.equal(world[4],2)
    assert.equal(world.readInt8(5),n?-1:0)
    await packet(57)
    const chunk=await packet(33)
    assert.equal(chunk.readUInt16LE(13),n?320:16)
    await packet(8);await packet(2);await packet(43)
    assert.equal((await packet(31)).readFloatBE(),0.5)
    assert.equal((await packet(3)).readBigInt64BE(8),-6000n)
    assert.equal((await packet(47)).readInt16BE(3),1)
    assert.equal((await packet(47)).readInt16BE(3),358)
    assert((await packet(52)).subarray(-16384).equals(Buffer.alloc(16384,5)))
    await packet(57);await packet(35)
    const ping=await packet(0)
    s.write(Buffer.from([1+ping.length,0,...ping,4,1,2,104,105]))
    assert((await packet(2)).includes('received hi'))
    s.write(Buffer.from([26,4,...Buffer.alloc(25)]))
    assert((await packet(2)).includes('moved 0 0 0'))
    if(!n){
      s.write(Buffer.from([7,1,5,...Buffer.from('/show')]))
      const preview=await packet(47)
      assert.equal(preview.readInt16BE(1),9)
      assert.equal(preview.readInt16BE(3),1)
      assert.equal(preview[5],4)
      for(let i=1;i<27;i++)await packet(47)
    }
  }finally{s.destroy()}
}
try{
  const ports=[]
  for await(const line of createInterface({input:server.stdout})){
    const row=JSON.parse(line)
    if(row.event==='ready')ports.push(+row.address.split(':')[1])
    if(ports.length===2)break
  }
  assert.equal(ports.length,2)
  for(const [i,port] of ports.entries()){
    await check(port,i,'Reject')
    await check(port,i,'First')
    await check(port,i,'Second')
  }
  console.log('OK multiple instances, classic and structure maps, events, actions, cache reuse')
}finally{server.kill();await exit;rmSync(dir,{recursive:true})}
