// Run from repository root with minecraft-data 3.120.0 and the reports directory as argv[2].
const mc = require('minecraft-data')
const fs = require('node:fs')
const {gzipSync} = require('node:zlib')
const versions = [4,5,47,107,108,109,110,210,315,316,335,338,340,393,401,404,477,480,485,490,498,573,575,578,735,736,751,753,...Array.from({length:25},(_,i)=>754+i)]
const out = []
let prior
for (const p of versions) {
  const table = {}
  let max = 0
  const add = (name,base,def,props,last) => {
    table[name] = [base,def,props]
    max = Math.max(max,last)
  }
  if (p >= 775) {
    const report = JSON.parse(fs.readFileSync(process.argv[2]+'/data-26.'+(p-774)+'/reports/blocks.json'))
    for (const [name,{states}] of Object.entries(report)) {
      const props = Object.keys(states[0].properties || {}).map(k=>[k,[...new Set(states.map(s=>s.properties[k]))]])
      props.sort(([a],[b])=>states.findIndex(s=>s.properties[b]!==states[0].properties[b])-states.findIndex(s=>s.properties[a]!==states[0].properties[a]))
      for (const s of states) {
        const offset = props.reduce((v,[k,values])=>v*values.length+values.indexOf(s.properties[k]),0)
        if (states[0].id+offset!==s.id) throw Error(name)
      }
      add(name.slice(10),states[0].id,states.find(s=>s.default).id,props,states.at(-1).id)
    }
  } else if (p >= 393) {
    for (const b of mc(p).blocksArray) {
      const props = b.states.map(s=>[s.name,(s.values || (s.type==='bool' ? ['true','false'] : Array.from({length:s.num_values},(_,i)=>i))).map(String)])
      if (props.reduce((n,[,v])=>n*v.length,1)!==b.maxStateId-b.minStateId+1) throw Error(b.name)
      add(b.name,b.minStateId,b.defaultState,props,b.maxStateId)
    }
  } else {
    const blocks = mc(p).blocks
    for (const [key,state] of Object.entries(mc.legacy.pc.blocks)) {
      const [id,meta] = key.split(':').map(Number)
      if (!blocks[id] || (p<47 && id===1 && meta)) continue
      const [name,fields] = state.slice(10).split('[')
      const props = fields ? fields.slice(0,-1).split(',').map(f=>f.split('=')) : []
      ;(table[name] ||= []).push([id*16+meta,props])
    }
  }
  const data = JSON.stringify([Math.max(13,Math.ceil(Math.log2(max+1))),table])
  if (prior===data) continue
  prior=data
  const payload=gzipSync(data), header=Buffer.alloc(6)
  header.writeUInt16BE(p)
  header.writeUInt32BE(payload.length,2)
  out.push(header,payload)
  console.log(p,Object.keys(table).length,max)
}
fs.writeFileSync('src/blocks.bin',Buffer.concat(out))

const legacy=Object.entries(mc.legacy.pc.blocks).map(([key,name])=>{
  const [id,meta]=key.split(':').map(Number)
  return (id*16+meta)+' '+name
})
fs.writeFileSync('src/legacy.txt',legacy.join('\n')+'\n')
