// node bridge/build.cjs /path/to/velocity.jar /path/to/output.jar
const fs=require('node:fs'),os=require('node:os'),path=require('node:path')
const {execFileSync}=require('node:child_process')
const classes=fs.mkdtempSync(path.join(os.tmpdir(),'hola-bridge-'))
const exe=name=>process.env.JAVA_HOME?path.join(process.env.JAVA_HOME,'bin',name):name
try{
  execFileSync(exe('javac'),['--release','21','-proc:none','-cp',path.resolve(process.argv[2]),'-d',classes,path.join(__dirname,'HolaBridge.java')],{stdio:'inherit'})
  fs.copyFileSync(path.join(__dirname,'velocity-plugin.json'),path.join(classes,'velocity-plugin.json'))
  execFileSync(exe('jar'),['--create','--file',path.resolve(process.argv[3]||'HolaBridge.jar'),'-C',classes,'.'],{stdio:'inherit'})
}finally{fs.rmSync(classes,{recursive:true})}
