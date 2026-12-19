// Rebuild the 26.x network data using verified, locally unpacked server distributions.
const fs=require('node:fs'), path=require('node:path'), os=require('node:os')
const {execFileSync}=require('node:child_process')
const {createHash}=require('node:crypto')
const root=path.resolve(process.argv[2])
const java=process.env.JAVA25||'java'
const classes=fs.mkdtempSync(path.join(os.tmpdir(),'hola-data-'))
function checked(file,hash){
 if(createHash('sha256').update(fs.readFileSync(file)).digest('hex')!==hash)throw Error('Unexpected distribution file '+file)
 return file
}
try{
 execFileSync('javac',['-proc:none','--release','21','-d',classes,path.join(__dirname,'RegistryExport.java')],{stdio:'inherit'})
 for(const v of ['26.1','26.2','26.3','26.4']){
   const files=[classes]
   for(const group of ['versions','libraries']){
     const lines=execFileSync('tar',['-xOf','server-'+v+'.jar','META-INF/'+group+'.list'],{cwd:root,encoding:'utf8'})
     for(const line of lines.trim().split(/\r?\n/)){
       const [hash,,rel]=line.split('\t')
       files.push(checked(path.join(root,group,rel),hash))
     }
   }
   execFileSync(java,['-XX:+UseSerialGC','-Xmx384m','-cp',files.join(path.delimiter),'RegistryExport','registry-'+v+'.gz'],{cwd:root,stdio:'inherit'})
 }
}finally{fs.rmSync(classes,{recursive:true})}
