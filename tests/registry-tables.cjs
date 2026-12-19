// Encode versioned vanilla registry data. Keep the server's own legacy dimension.
const fs=require('node:fs')
const mc=require('minecraft-data')
const nbt=require('prismarine-nbt')
const {gzipSync}=require('node:zlib')
const output=[]
function vi(n){return n<128?[n]:[128|(n&127),...vi(n>>>7)]}
function string(s){return [...vi(Buffer.byteLength(s)),...Buffer.from(s)]}
function encode(value){return nbt.writeUncompressed({...value,name:''})}
for(const p of [751,753,...Array.from({length:21},(_,i)=>754+i)]){
  const codec=mc(p).loginPacket.dimensionCodec
  const packets=[]
  if(p<766){
    const value={...codec.value}
    delete value['minecraft:dimension_type']
    const rows=value['minecraft:worldgen/biome'].value.value.value.value
    rows.sort((a,b)=>Number(b.name.value==='minecraft:plains')-Number(a.name.value==='minecraft:plains'))
    rows.forEach((v,i)=>v.id.value=i)
    packets.push(encode({type:'compound',value}).subarray(3,-1))
  }else{
    for(const {id,entries} of Object.values(codec)){
      const first=id==='minecraft:dimension_type'?'minecraft:overworld':id==='minecraft:worldgen/biome'?'minecraft:plains':null
      const list=[...entries].sort((a,b)=>Number(b.key===first)-Number(a.key===first)||(id==="minecraft:dimension_type"?(a.key<b.key?-1:1):0))
      const pieces=[Buffer.from([...string(id),...vi(list.length)])]
      for(const {key,value} of list){
        if(!value)throw Error(key)
        pieces.push(Buffer.from([...string(key),1,10]),encode(value).subarray(3))
      }
      packets.push(Buffer.concat(pieces))
    }
  }
  const data=gzipSync(Buffer.concat(packets.flatMap(b=>{
    const size=Buffer.alloc(4)
    size.writeUInt32BE(b.length)
    return [size,b]
  })))
  const header=Buffer.alloc(6)
  header.writeUInt16BE(p)
  header.writeUInt32BE(data.length,2)
  output.push(header,data)
}
for(let p=775;p<=778;p++){
  const data=fs.readFileSync(process.argv[2]+'/registry-26.'+(p-774)+'.gz')
  const header=Buffer.alloc(6)
  header.writeUInt16BE(p)
  header.writeUInt32BE(data.length,2)
  output.push(header,data)
}
fs.writeFileSync('src/registry-data.bin',Buffer.concat(output))
