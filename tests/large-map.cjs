// Optional independent decoder fixture. 1,024 chunks with a direct palette at spawn.
const {gzipSync}=require('node:zlib')
const {writeFileSync}=require('node:fs')
const mc=require('minecraft-data')(769)
const blocks=mc.blocksArray.slice(0,320)
const sign=blocks.indexOf(mc.blocksByName.oak_sign)
if(sign<0)throw Error("Fixture requires an oak sign")
const tag=(id,s)=>[id,0,s.length,...Buffer.from(s)]
const int=n=>[n>>>24,n>>>16,n>>>8,n&255]
module.exports=function generate(file){
  const root=[10,0,0,...tag(10,'Schematic'),...tag(2,'Width'),2,0,...tag(2,'Length'),2,0,
    ...tag(2,'Height'),0,32,...tag(10,'Blocks'),...tag(10,'Palette')]
  const cells=Buffer.alloc(512*512*32+blocks.length-128)
  let cursor=0,offset=0
  for(const [i,b] of blocks.entries()){
    root.push(...tag(3,'minecraft:'+b.name),...int(i))
    const index=256+i%16+512*(256+(i>>4)%16)+512*512*(i>>8)
    cursor=index+offset
    if(i>=128){
      cells[cursor++]=128|(i&127)
      offset++
      cells[cursor]=i>>7
    }else cells[cursor]=i
  }
  root.push(0,...tag(7,'Data'),...int(cells.length))
  const text=s=>[0,s.length,...Buffer.from(s)]
  const tail=[...tag(9,'BlockEntities'),10,...int(1),...tag(8,'Id'),...text('minecraft:sign'),
    ...tag(11,'Pos'),...int(3),...int(256+sign%16),...int(sign>>8),...int(256+(sign>>4)%16),...tag(10,'Data')]
  for(const side of ['front_text','back_text']){
    tail.push(...tag(10,side),...tag(9,'messages'),8,...int(4),...text('Hola '+side),...text(''),...text(''),...text(''),0)
  }
  tail.push(0,0,0,0,0)
  writeFileSync(file,gzipSync(Buffer.concat([Buffer.from(root),cells,Buffer.from(tail)])))
  return blocks
}
