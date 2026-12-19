// Repeatable local benchmark. Time until all clients receive the entire 5x5 view.
const fs=require('node:fs'),path=require('node:path'),net=require('node:net')
const {once}=require('node:events'),{spawn}=require('node:child_process')
const dir=fs.mkdtempSync(path.join(require('node:os').tmpdir(),'hola-bench-'))
const config=fs.readFileSync(path.join(__dirname,'../config.example.toml'),'utf8').split('[limbo]')[0]
require('./large-map.cjs')(path.join(dir,'large.schem'))
const cache=process.argv[3]
fs.writeFileSync(path.join(dir,'config.toml'),config.replace('25566','0')+`
[limbo]
schematic = "large.schem"
schematic_origin = [-256,0,-256]
compression_threshold = 128
${cache===undefined?'':'cache_mib = '+Number(cache)}
`)
const server=spawn(path.resolve(process.argv[2]),[],{cwd:dir,stdio:['ignore','pipe','inherit']})
const exit=once(server,'exit')
async function client(i,port){
  const s=net.createConnection(port,'127.0.0.1')
  s.setTimeout(15000,()=>s.destroy(Error('timeout')))
  const user=Buffer.from('Bench'+i)
  s.write(Buffer.from([7,0,47,1,97,port>>8,port&255,2,user.length+2,0,user.length,...user]))
  let buf=Buffer.alloc(0),chunks=0
  for await (const bytes of s){
    buf=Buffer.concat([buf,bytes])
    while(buf.length){
      let n=0,k=0
      while(k<buf.length){const b=buf[k++];n|=(b&127)<<(7*(k-1));if(b<128)break}
      if(buf.length<k+n)break
      const frame=buf.subarray(k,k+n)
      buf=buf.subarray(k+n)
      // Only chunk packets in this fixture exceed 12 KiB before compression.
      if((frame[0]&128) && (frame[0]&127)+((frame[1]&127)<<7)>=12000 && ++chunks===25)return
    }
  }
  throw Error('unexpected EOF')
}
async function run(){
  const [line]=await Promise.race([once(server.stdout,'data'),exit.then(()=>{throw Error('startup failed')})])
  const port=+line.toString().match(/127\.0\.0\.1:(\d+)/)[1]
  for(let i=0;i<4;i++){
    const t=performance.now()
    await Promise.all(Array.from({length:80},(_,j)=>client(i*80+j,port)))
    console.log('80 clients',Math.round(performance.now()-t),'ms')
    await new Promise(r=>setTimeout(r,150))
  }
}
run().finally(async()=>{server.kill();await exit;fs.rmSync(dir,{recursive:true})})
