// Optional independent decoder fixture. 1,024 chunks with a direct palette at spawn.
const {gzipSync}=require('node:zlib')
const {writeFileSync}=require('node:fs')
const blocks=require('minecraft-data')(769).blocksArray.slice(0,320)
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
  writeFileSync(file,gzipSync(Buffer.concat([Buffer.from(root),cells,Buffer.alloc(3)])))
  return blocks
}
