// Local-only sustained connection test. Run with Node 20+.
import net from 'node:net'
import {spawn,execFileSync} from 'node:child_process'
import {once} from 'node:events'
import {readFileSync,mkdtempSync,writeFileSync,rmSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {resolve,join} from 'node:path'
import {setTimeout as delay} from 'node:timers/promises'
import assert from 'node:assert/strict'

const count=Number(process.argv[3]||100), seconds=Number(process.argv[4]||60)
assert(Number.isInteger(count)&&count>0&&count<=1000&&seconds>=20&&seconds<=3600)
const dir=mkdtempSync(join(tmpdir(),'hola-load-'))
const host='127.0.0.1'
const config=readFileSync(new URL('../config.example.toml',import.meta.url),'utf8')
writeFileSync(join(dir,'config.toml'),config.replace('25566','0').replace('max_players = 100','max_players = '+count))
const proc=spawn(resolve(process.argv[2]),[],{cwd:dir,stdio:['ignore','pipe','inherit']})
const exit=once(proc,'exit')
function rss(){
    if(process.platform==='win32')return Number(execFileSync('powershell.exe',['-NoProfile','-Command','(Get-Process -Id '+proc.pid+').WorkingSet64']).toString().trim())
    return Number(readFileSync('/proc/'+proc.pid+'/status','utf8').match(/VmRSS:\s+(\d+)/)[1])*1024
}
const clients=[]
let dropped=0
try{
    const [line]=await Promise.race([once(proc.stdout,'data'),exit.then(()=>{throw Error('startup failed')})])
    const port=Number(line.toString().match(/127\.0\.0\.1:(\d+)/)[1])
    const baseline=rss()
    for(let i=0;i<count;i++){
        const socket=net.createConnection(port,host)
        const client={socket,pings:0}
        clients.push(client)
        socket.on('error',()=>{}).on('close',()=>dropped++)
        let data=Buffer.alloc(0)
        socket.on('data',block=>{
            data=Buffer.concat([data,block])
            while(data.length){
                let size=0,k=0
                do{if(k>=data.length)return;size|=(data[k]&127)<<(7*k)}while(data[k++]&128)
                if(data.length<k+size)return
                if(data[k]===0){socket.write(data.subarray(0,k+size));client.pings++}
                data=data.subarray(k+size)
            }
        })
        await once(socket,'connect')
        const name=Buffer.from('Load'+i)
        socket.write(Buffer.from([7,0,47,1,97,port>>8,port&255,2,name.length+2,0,name.length,...name]))
    }
    const samples=[]
    for(let t=0;t<seconds;t+=10){
        await delay(Math.min(10,seconds-t)*1000)
        samples.push(rss())
    }
    const minPings=Math.min(...clients.map(c=>c.pings))
    console.log(JSON.stringify({count,seconds,dropped,minPings,baselineBytes:baseline,samplesBytes:samples}))
    assert.equal(dropped,0)
    assert(minPings>=Math.floor(seconds/10))
}finally{
    for(const {socket} of clients)socket.destroy()
    proc.kill()
    await exit
    rmSync(dir,{recursive:true})
}
