// Independent wire check for the full and known-pack registry encodings.
const fs=require('node:fs'),assert=require('node:assert/strict'),zlib=require('node:zlib')
const ids=fs.readFileSync('src/registries.txt','utf8').trim().split(/\r?\n/)
let file=fs.readFileSync('src/registry-data.bin')
function verify(p,raw){
 const expected=new Map()
 for(const line of ids){
   const [first,last,group,...keys]=line.split(' ')
   if(p>=+first&&p<=+last)expected.set('minecraft:'+group,keys)
 }
 const total=expected.size
 while(raw.length){
   const n=raw.readUInt32BE()
   assert(n>0&&n<2097152&&n<=raw.length-4)
   const b=raw.subarray(4,n+4)
   raw=raw.subarray(4+n)
   let i=0
   function vi(){
     let result=0
     for(let k=0;k<35;k+=7){const c=b.readUInt8(i++);result|=(c&127)<<k;if(c<128)return result}
     throw Error('Bad VarInt')
   }
   function str(){const n=vi();i+=n;return b.subarray(i-n,i).toString()}
   function nbt(t,depth=0){
     assert(depth<128)
     if(t>=1&&t<=6)i+=[0,1,2,4,8,4,8][t]
     else if(t===8)i+=2+b.readUInt16BE(i)
     else if(t===10){
       for(;;){
         const child=b.readUInt8(i++)
         if(!child)break
         i+=2+b.readUInt16BE(i)
         nbt(child,depth+1)
       }
     }else if(t===9){
       const child=b.readUInt8(i++),count=b.readUInt32BE(i)
       i+=4
       assert(count<=b.length)
       for(let j=0;j<count;j++)nbt(child,depth+1)
     }else if([7,11,12].includes(t))i+=4+b.readUInt32BE(i)*(t===7?1:t===11?4:8)
     else throw Error('Bad tag '+t)
     assert(i<=b.length)
   }
   const group=str()
   const list=expected.get(group)
   assert(list,group)
   assert.equal(vi(),list.length)
   for(const name of list){
     assert.equal(str(),'minecraft:'+name)
     assert.equal(b[i++],1)
     nbt(b.readUInt8(i++))
   }
   assert.equal(i,n)
   expected.delete(group)
 }
 assert.equal(expected.size,0)
 console.log('OK',p,total,'registries')
}
const seen=[]
while(file.length){
 const p=file.readUInt16BE(),n=file.readUInt32BE(2)
 if(p>=775){verify(p,zlib.gunzipSync(file.subarray(6,6+n)));seen.push(p)}
 file=file.subarray(6+n)
}
assert.deepEqual(seen,[775,776,777,778])
