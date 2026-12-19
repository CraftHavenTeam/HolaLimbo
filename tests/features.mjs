import {spawn} from 'node:child_process'
import {once} from 'node:events'
import {createConnection} from 'node:net'
import {mkdtempSync,readFileSync,writeFileSync,rmSync,mkdirSync,copyFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {resolve,join} from 'node:path'
import {gzipSync,inflateSync,deflateSync} from 'node:zlib'
import assert from 'node:assert/strict'

const dir=mkdtempSync(join(tmpdir(),'hola-features-'))
const file=n=>join(dir,n)
const exe=resolve(process.argv[2])
const vi=n=>n<128?[n]:[(n&127)|128,...vi(n>>>7)]
const str=s=>[...vi(Buffer.byteLength(s)),...Buffer.from(s)]
const tag=(id,s)=>[id,0,s.length,...Buffer.from(s)]
const template=readFileSync(new URL('../config.example.toml',import.meta.url),'utf8').split('[limbo]')[0].replace('25566','0')
function schematic(v3){
    const root=[10,0,0]
    if(v3)root.push(...tag(10,'Schematic'))
    for(const n of ['Width','Length','Height'])root.push(...tag(2,n),0,n==='Width'?65:1)
    if(v3)root.push(...tag(10,'Blocks'))
    root.push(...tag(10,'Palette'),...tag(3,'minecraft:stone'),0,0,0,0, ...tag(3,'minecraft:oak_log[axis=x]'),0,0,1,1, ...tag(3,'minecraft:oak_sign[rotation=0]'),0,0,0,1,0,
        ...tag(7,v3?'Data':'BlockData'),0,0,0,128, ...Array(16).fill(vi(257)).flat(),0,1,...Array(47).fill(vi(257)).flat())
    const text=s=>[0,s.length,...Buffer.from(s)]
    root.push(...tag(9,'BlockEntities'),10,0,0,0,1,...tag(8,'Id'),...text('minecraft:sign'),
        ...tag(11,'Pos'),0,0,0,3,0,0,0,17,0,0,0,0,0,0,0,0)
    if(v3)root.push(...tag(10,'Data'),...tag(10,'front_text'),...tag(9,'messages'),8,0,0,0,4,
        ...text('Hola'),...text(''),...text(''),...text(''),0,0)
    else root.push(...tag(8,'Text1'),...text(JSON.stringify({text:'Hola',clickEvent:{action:'run_command',value:'/example'}})))
    root.push(0,0)
    if(v3)root.push(0,0)
    writeFileSync(file('test.schem'),gzipSync(Buffer.from(root)))
}
async function connect(port,host){
    const socket=createConnection(port,'127.0.0.1')
    socket.setTimeout(5000,()=>socket.destroy(Error('timeout')))
    await once(socket,'connect')
    const stream=socket.iterator({destroyOnReturn:false})
    let buf=Buffer.alloc(0),compressed=false
    async function take(n){
        while(buf.length<n){
            const block=await stream.next()
            if(block.done)throw Error('EOF')
            buf=Buffer.concat([buf,block.value])
        }
        const b=buf.subarray(0,n)
        buf=buf.subarray(n)
        return b
    }
    async function packet(id){
        let len=0,i=0,b
        do{b=(await take(1))[0];len|=(b&127)<<i;i+=7}while(b&128)
        let data=await take(len)
        if(compressed){
            let k=0
            while(data[k++]&128){}
            data=data[0]?inflateSync(data.subarray(k)):data.subarray(k)
        }
        assert.equal(data[0],id)
        if(id===3)compressed=true
        return data.subarray(1)
    }
    function send(...b){
        if(compressed)b=b.length>=32?[...vi(b.length),...deflateSync(Buffer.from(b))]:[0,...b]
        socket.write(Buffer.from([...vi(b.length),...b]))
    }
    send(0,47,...str(host),port>>8,port&255,2)
    send(0,...str('Alex'))
    return {socket,send,packet}
}
async function run(legacy){
    schematic(legacy)
    writeFileSync(file('config.toml'),template+`
[limbo]
legacy = ${legacy}
trusted_proxies = ["127.0.0.1"]
bungeeguard_file = "${legacy?'guard.secret':''}"
compression_threshold = 32
per_ip = 1
json_logs = true
spawn = [4.0,70.0,6.0]
schematic = "test.schem"
schematic_origin = [-16, 0, 0]
plugins = true
tab_header = "Header"
title = "Ready"
action_bar = "Wait"
[limbo.commands]
info = "chat:Connected as {player}"
`)
    const proc=spawn(exe,[],{cwd:dir,stdio:['ignore','pipe','inherit']})
    const exit=once(proc,'exit')
    const address=token=>['localhost','192.0.2.1','123456781234123412341234567890ab',JSON.stringify([{name:'bungeeguard-token',value:token},{name:'textures',value:'skin',signature:'sig'}])].join('\0')
    try{
        const [ready]=await Promise.race([once(proc.stdout,'data'),exit.then(()=>{throw Error('startup failed')})])
        const port=Number(JSON.parse(ready).address.split(':')[1])
        if(legacy){
            const bad=await connect(port,address('wrong'))
            await assert.rejects(bad.packet(3),/EOF/)
        }
        const host=legacy?address('test'):'localhost'
        const {socket,packet,send}=await connect(port,host)
        await packet(3)
        await packet(2)
        await packet(1)
        await packet(57)
        const chunk=await packet(33)
        assert.equal(chunk.readUInt16LE(13),16)
        assert.equal(chunk.readUInt16LE(15),63*16)
        const sign=await packet(51)
        assert.equal(sign.readBigUInt64BE(),1n<<38n)
        assert.deepEqual(JSON.parse(sign.subarray(9,9+sign[8]).toString()),{text:'Hola'})
        assert.equal((await packet(8)).readDoubleBE(8),70)
        await packet(2)
        if(legacy)assert((await packet(56)).includes('skin'))
        assert((await packet(71)).includes('Header'))
        assert((await packet(69)).includes('Ready'))
        assert((await packet(2)).includes('Wait'))
        assert((await packet(2)).includes('Welcome to Hola Limbo'))
        send(0,...await packet(0))
        const neighbors=new Set()
        for(let i=0;i<3;i++){
            const data=await packet(33)
            neighbors.add(data.readInt32BE())
            assert.equal(data.readUInt16LE(13),17*16+4)
        }
        assert.deepEqual(neighbors,new Set([-1,1,2]))
        const pos=Buffer.alloc(25)
        pos.writeDoubleBE(24)
        pos.writeDoubleBE(70,8)
        send(4,...pos)
        assert.equal((await packet(33)).readInt32BE(),3)
        send(1,...str('/hello'))
        assert((await packet(69)).includes('Hello, Alex'))
        const extra=await connect(port,host)
        assert((await extra.packet(0)).includes('Too many'))
        extra.socket.destroy()
        await new Promise(r=>setTimeout(r,250))
        send(1,...str('/info'))
        assert((await packet(2)).includes('Connected as Alex'))
        socket.destroy()
        console.log('OK',legacy?'BungeeGuard + v3':'direct + v2')
    }finally{proc.kill();await exit}
}
try{
    mkdirSync(file('plugins'))
    copyFileSync(new URL('../examples/hello.rhai',import.meta.url),file('plugins/hello.rhai'))
    writeFileSync(file('guard.secret'),'test')
    await run(false)
    await run(true)
}finally{rmSync(dir,{recursive:true,maxRetries:3})}
