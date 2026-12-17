// Build an index of vanilla resource identifiers only. No code or NBT is imported.
// Input: mcmeta registry summaries and the extracted Mojang server jars (see README).
const fs=require('node:fs'),path=require('node:path'),{execFileSync}=require('node:child_process')
const base=path.resolve(process.argv[2])
const versions=['1.20.6','1.21.1','1.21.3','1.21.4','1.21.5','1.21.6','1.21.8','1.21.10','1.21.11','26.1','26.2','26.3','26.4']
const groups={
  766:'dimension_type worldgen/biome damage_type chat_type trim_material trim_pattern wolf_variant banner_pattern',
  767:'painting_variant enchantment jukebox_song',
  768:'instrument',
  770:'wolf_sound_variant cat_variant frog_variant cow_variant chicken_variant pig_variant test_environment test_instance',
  771:'dialog',
  774:'timeline zombie_nautilus_variant',
  775:'world_clock cat_sound_variant chicken_sound_variant cow_sound_variant pig_sound_variant'
}
const ranges=new Map()
for(const [i,v] of versions.entries()){
  const p=766+i
  const keys=p<775?require(path.join(base,'ids-'+v+'.json')):{}
  const list=p<775?[]:execFileSync('tar',['-tf',path.join(base,'versions',v,'server-'+v+'.jar')],{encoding:'utf8',maxBuffer:8e6}).split(/\r?\n/)
  for(const [first,group] of Object.entries(groups)){
    if(p<Number(first))continue
    for(const kind of group.split(' ')){
      const prefix='data/minecraft/'+kind+'/'
      const ids=p<775?keys[kind]:list.filter(s=>s.startsWith(prefix)&&s.endsWith('.json')).map(s=>s.slice(prefix.length,-5))
      if(!ids?.length)throw Error(v+' missing '+kind)
      const preferred=kind==='dimension_type'?'overworld':kind==='worldgen/biome'?'plains':''
      ids.sort((a,b)=>Number(b===preferred)-Number(a===preferred)||(a<b?-1:a>b?1:0))
      const key=[kind,...ids].join(' ')
      const prev=ranges.get(key)
      if(prev&&prev[1]!==p-1)throw Error('Noncontinuous range: '+kind)
      ranges.set(key,[prev?.[0]??p,p])
    }
  }
}
const lines=Array.from(ranges,([k,[a,b]])=>a+' '+b+' '+k)
fs.writeFileSync(path.join(__dirname,'../src/registries.txt'),lines.join('\n')+'\n')
