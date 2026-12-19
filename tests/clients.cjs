// Optional independent decoder test. Install minecraft-protocol outside the server.
const mc=require('minecraft-protocol')
const {spawn}=require('node:child_process')
const {once}=require('node:events')
const fs=require('node:fs'),os=require('node:os'),path=require('node:path')
const dir=fs.mkdtempSync(path.join(os.tmpdir(),'hola-client-'))
const conf=fs.readFileSync(path.join(__dirname,'../config.example.toml'),'utf8').split('[limbo]')[0].replace('25566','0')
fs.writeFileSync(path.join(dir,'config.toml'),conf+'\n[limbo]\ncompression_threshold=128\ntitle="Ready"\nboss_bar="Hola"\ntab_header="Players"\nplugins=true\n')
if(process.env.HOLA_ACTIONS){
 fs.writeFileSync(path.join(dir,'test.map'),Buffer.alloc(16384,5))
 fs.appendFileSync(path.join(dir,'config.toml'),'maps={logo="test.map"}\non_spawn=["time:6000","xp:0.5 3 30","slot:37 stone 5","block:1 2 3 stone","map:logo","weather:rain"]\n')
}
const fixture=process.env.HOLA_LARGE_MAP && require('./large-map.cjs')(path.join(dir,'large.schem'))
if(fixture)fs.appendFileSync(path.join(dir,'config.toml'),'schematic="large.schem"\nschematic_origin=[-256,0,-256]\n')
fs.mkdirSync(path.join(dir,'plugins'))
fs.copyFileSync(path.join(__dirname,'../examples/hello.rhai'),path.join(dir,'plugins/hello.rhai'))
const server=spawn(path.resolve(process.argv[2]),[],{cwd:dir,stdio:['ignore','pipe','inherit']})
const versions=process.argv.slice(3)
async function check(version,port){
  const Chunk=version==='1.7'?null:require('prismarine-chunk')(version)
  const client=mc.createClient({host:'127.0.0.1',port,version,username:'HolaTest',auth:'offline',hideErrors:true})
  // The headless client has no bundled assets. Advertise the same core as a vanilla client.
  const write=client.write.bind(client)
  client.write=(name,data)=>write(name,name==='select_known_packs'?{packs:process.env.HOLA_NO_PACK?[]:[{namespace:'minecraft',id:'core',version}]}:data)
  const seen=new Set()
  await new Promise((resolve,reject)=>{
    let finished=false
    const timer=setTimeout(()=>done('timeout'),10000)
    function done(reason){
      if(finished)return
      finished=true
      clearTimeout(timer)
      client.end()
      if(reason)reject(Error(version+' '+reason+' '+[...seen].join(',')))
      else resolve()
    }
    client.on('error',e=>done(e.message))
    client.on('end',()=>done('closed'))
    client.on('packet',(packet,meta)=>{
      if(meta.state!=='play')return
      seen.add(meta.name)
      if(meta.name==='map_chunk'){
        try{
          if(!Chunk){
            if(require('node:zlib').inflateSync(packet.compressedChunkData).length!==10496)throw Error('Invalid legacy section')
            return
          }
          const modern=require('minecraft-data')(version).version.version>=766
          const chunk=new Chunk({minY:modern?-64:0,worldHeight:modern?384:256})
          chunk.load(packet.chunkData,packet.bitMap,true,true)
          if(fixture && packet.x===0 && packet.z===0){
            const signs=JSON.stringify(packet.blockEntities)
            if(!signs?.includes('Hola front_text'))throw Error('Missing sign text')
            if(require('minecraft-data')(version).version.version>=763&&!signs.includes('Hola back_text'))throw Error('Missing back text')
            const table=require('minecraft-data')(version).blocksByName
            for(const [i,b] of fixture.entries()){
              const pos=new (require('vec3').Vec3)(i%16,i>>8,(i>>4)%16)
              const alias=b.name.endsWith('_wall_sign')?'wall_sign':b.name.endsWith('_sign')&&!b.name.endsWith('hanging_sign')?'sign':{short_grass:'grass',dirt_path:'grass_path',water_cauldron:'cauldron'}[b.name]
              const expected=(table[b.name]??table[alias]??table.stone).defaultState
              if(chunk.getBlockStateId(pos)!==expected)throw Error('Wrong state for '+b.name+' at '+pos+' got '+chunk.getBlockStateId(pos))
            }
          }
          if(chunk.getBlockStateId(new (require('vec3').Vec3)(8,64,8))!==0)throw Error('Spawn is obstructed')
        }catch(e){done('chunk: '+e.message)}
      }
      if(meta.name==='keep_alive'){
        const required=['login','map_chunk','position'];if(process.env.HOLA_ACTIONS)required.push('experience','update_time','set_slot','map','block_change','game_state_change')
        const ready=required.every(n=>seen.has(n))
        done(ready?null:'missing world packets')
      }
    })
  })
}
async function run(){
  const [ready]=await once(server.stdout,'data')
  const port=Number(ready.toString().match(/127\.0\.0\.1:(\d+)/)[1])
  for(const version of versions.length?versions:mc.supportedVersions){
    try{await check(version,port);await check(version,port);console.log('OK',version)}
    catch(e){console.error('FAIL',e.message.slice(0,350));process.exitCode=1}
  }
}
const exit=once(server,'exit')
run().finally(async()=>{server.kill();await exit;fs.rmSync(dir,{recursive:true,maxRetries:3})})
