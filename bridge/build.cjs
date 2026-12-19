// node bridge/build.cjs /path/to/velocity.jar /path/to/output.jar
const fs=require('node:fs'),os=require('node:os'),path=require('node:path')
const {execFileSync}=require('node:child_process')
const classes=fs.mkdtempSync(path.join(os.tmpdir(),'hola-bridge-'))
const exe=name=>process.env.JAVA_HOME?path.join(process.env.JAVA_HOME,'bin',name):name
const api=process.argv[4]
const cp=[path.resolve(process.argv[2])]
if(api)cp.push(path.resolve(api))
try{
  execFileSync(exe('javac'),['--release','21','-proc:none','-cp',cp.join(path.delimiter),'-d',classes,path.join(__dirname,api?'HolaWorlds.java':'HolaBridge.java')],{stdio:'inherit'})
  fs.copyFileSync(path.join(__dirname,api?'worlds.json':'velocity-plugin.json'),path.join(classes,'velocity-plugin.json'))
  execFileSync(exe('jar'),['--create','--file',path.resolve(process.argv[3]||'HolaBridge.jar'),'-C',classes,'.'],{stdio:'inherit'})
}finally{fs.rmSync(classes,{recursive:true})}
