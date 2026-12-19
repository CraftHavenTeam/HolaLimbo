const {execFileSync} = require('node:child_process')
const {mkdtempSync, mkdirSync, writeFileSync, rmSync} = require('node:fs')
const {join} = require('node:path')
const temp = mkdtempSync(join(require('node:os').tmpdir(), 'hola-java-'))
function run(tool,...args) {
  execFileSync(process.env.JAVA_HOME ? join(process.env.JAVA_HOME,'bin',tool) : tool,args,{stdio:'inherit'})
}

try {
  const [source='examples/java/Welcome.java', provider='example.Welcome'] = process.argv.slice(2)
  const sdk = join(temp,'sdk'), plugin = join(temp,'plugin')
  mkdirSync('dist',{recursive:true})
  run('javac','--release','21','-d',sdk,'java/HolaPlugin.java','java/Event.java','java/HolaAPI.java','java/Host.java')
  run('jar','--create','--file','dist/HolaAPI.jar','--main-class','holalimbo.Host','-C',sdk,'.')
  run('javac','--release','21','-cp','dist/HolaAPI.jar','-d',plugin,source)
  const services = join(plugin,'META-INF','services')
  mkdirSync(services,{recursive:true})
  writeFileSync(join(services,'holalimbo.HolaPlugin'),provider+'\n')
  run('jar','--create','--file','dist/'+provider.split('.').pop()+'.jar','-C',plugin,'.')
} finally {
  rmSync(temp,{recursive:true,force:true})
}
