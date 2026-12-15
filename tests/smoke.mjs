// Run with Node.js 20+ and the compiled server executable as argument.
import {spawn} from 'node:child_process'
import {createConnection,createServer} from 'node:net'
import {mkdtempSync,readFileSync,writeFileSync,rmSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {resolve,join} from 'node:path'
import {once} from 'node:events'
import {createHmac} from 'node:crypto'
import assert from 'node:assert/strict'

const exe=resolve(process.argv[2])
const host='127.0.0.1'
const dir=mkdtempSync(join(tmpdir(),'hola-'))
const versions=[4,5,47,107,108,109,110,210,315,316,335,338,340,393,401,404,477,480,485,490,498,573,575,578]
versions.push(735,736,751,753,...Array.from({length:25},(_,i)=>754+i))
function vi(n){return n<128?[n]:[(n&127)|128,...vi(n>>>7)]}
function str(s){let b=Buffer.from(s);return [...vi(b.length),...b]}
async function check(port,v,mode){
    const socket=createConnection({host,port})
    socket.setTimeout(5000,()=>socket.destroy(new Error('timeout '+v)))
    const stream=socket.iterator({destroyOnReturn:false})
    let buf=Buffer.alloc(0)
    async function read(n){
        while(buf.length<n){
            const part=await stream.next()
            assert(!part.done,'unexpected EOF '+v)
            buf=Buffer.concat([buf,part.value])
        }
        const data=buf.subarray(0,n)
        buf=buf.subarray(n)
        return data
    }
    async function packet(id){
        let len=0,shift=0,b
        do{b=(await read(1))[0];len|=(b&127)<<shift;shift+=7}while(b&128)
        const p=await read(len)
        if(id===null)return p
        assert.equal(p[0],id,'packet for '+v)
        return p.subarray(1)
    }
    function send(...data){socket.write(Buffer.from([...vi(data.length),...data]))}
    try{
        send(0,...vi(v),...str(host),port>>8,port&255,2)
        send(0,...str('Alex'),...Buffer.alloc(v>=764?16:v===760?2:v>=759?1:0))
        if(mode && v<393){await packet(0);return}
        if(mode){
            const q=await packet(4)
            assert.deepEqual(q,Buffer.from([1,...str('velocity:player_info'),1]))
            const body=Buffer.from([1,...str(host),...Buffer.alloc(16,1),...str('Alex'),0])
            const tag=createHmac('sha256',mode==='bad'?'invalid':'test-secret').update(body).digest()
            send(2,1,1,...tag,...body)
            if(mode==='bad'){await packet(0);return}
        }
        const success=await packet(2)
        assert(success.includes('Alex'))
        if(mode)assert(success.includes(v>=735?Buffer.alloc(16,1):'01010101-0101-0101-0101-010101010101'))
        if(v>=764){
            send(3)
            if(v>=766){
                const q=await packet(14)
                const start=1+str('minecraft').length+str('core').length
                send(7,1,...q.subarray(1,start+1+q[start]))
                let count=0
                for(;;){
                    const reg=await packet(null)
                    if(reg[0]===3)break
                    assert.equal(reg[0],7)
                    count++
                }
                assert(count>=8)
                send(3)
            }else{
                assert((await packet(5)).includes('minecraft:dimension_type'))
                await packet(2)
                send(2)
            }
        }
        if(v>=735){
            const join=await packet(null)
            assert(join.includes('minecraft:overworld'))
            if(v>=765)assert.equal((await packet(null))[1],13)
            assert.equal((await packet(null)).length,10)
            assert.equal((await packet(null)).length,v>=768?62:v>=755&&v<=761?36:35)
            assert((await packet(null)).includes('Alex'))
            const ping=await packet(null)
            assert.equal(ping.readBigUInt64BE(1),1n)
            const reply=v<755?16:v<759?15:v===759||v===761?17:v<764?18:v===764?20:v===765?21:v<768?24:v<771?26:v<775?27:28
            send(reply,...ping.subarray(1))
            return
        }
        await packet(v<=47?1:v<393?35:v<573?37:38)
        await packet(v<=47?57:v<338?43:v<393?44:v<477?46:v<573?49:50)
        if(v===47)await packet(33)
        await packet(v<=47?8:v<338?46:v<393?47:v<477?50:v<573?53:54)
        await packet(v<=47?2:v<393||v>=573?15:14)
        const ping=v<=47?0:v<393?31:v>=477&&v<573?32:33
        const reply=v<=47?0:v===335?12:v<393?11:v<477?14:15
        const challenge=await packet(ping)
        assert.equal(challenge.length,v<47?4:v<340?1:8)
        send(reply,...challenge)
        if(v===4)assert.equal((await packet(ping)).readInt32BE(),2)
    }finally{socket.destroy()}
}
async function run(modern){
    const probe=createServer().listen(0,host)
    await once(probe,'listening')
    const port=probe.address().port
    probe.close()
    await once(probe,'close')
    const template=readFileSync(new URL('../config.example.toml',import.meta.url),'utf8')
    writeFileSync(join(dir,'config.toml'),template.replace('25566',String(port)).replace('enabled = false','enabled = '+modern))
    writeFileSync(join(dir,'forwarding.secret'),'test-secret\r\n')
    const proc=spawn(exe,[],{cwd:dir,stdio:['ignore','pipe','inherit']})
    const exit=once(proc,'exit')
    try{
        await Promise.race([once(proc.stdout,'data'),exit.then(()=>{throw Error('startup failed')})])
        for(const v of versions)await check(port,v,modern)
        if(modern)await check(port,578,'bad')
        console.log('OK',modern?'Velocity':'direct',versions.length)
    }finally{proc.kill();await exit}
}
try{await run(false);await run(true)}finally{rmSync(dir,{recursive:true})}
