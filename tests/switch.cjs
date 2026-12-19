// Requires a local Velocity 3.5.1 jar, its default TOML, Java 21 and minecraft-protocol.
const mc=require('minecraft-protocol')
const {spawn}=require('node:child_process')
const {once}=require('node:events')
const fs=require('node:fs'),os=require('node:os'),path=require('node:path')
const {randomBytes}=require('node:crypto')
const {setTimeout:delay}=require('node:timers/promises')
const dir=fs.mkdtempSync(path.join(os.tmpdir(),'hola-switch-'))
const children=[]
const worlds=process.env.HOLA_WORLDS
let log=''
function consoleCommand(command){children[2].child.stdin.write('holaworld '+command+'\n')}
async function expectLog(message){
  for(let i=0;i<150;i++){
    if(log.includes(message))return
    await delay(100)
  }
  throw Error('Missing '+message)
}
function start(command,args,cwd){
  const child=spawn(command,args,{cwd,stdio:['pipe','pipe','inherit']})
  children.push({child,exit:once(child,'exit')})
  return child
}
async function test(version){
  const c=mc.createClient({host:'127.0.0.1',port:39565,version,username:'SwitchTester',auth:'offline'})
  const write=c.write.bind(c)
  c.write=(name,data)=>write(name,name==='select_known_packs'?{packs:[{namespace:'minecraft',id:'core',version}]}:data)
  try{
    await new Promise((resolve,reject)=>{
      const timeout=setTimeout(()=>reject(Error('timeout '+version)),15000)
      let switched=false,entered=false,seen=false
      c.on('error',reject)
      c.on('end',()=>{clearTimeout(timeout);reject(Error('unexpected end'))})
      c.on('packet',(packet,meta)=>{
        if(!['chat','system_chat'].includes(meta.name))return
        const message=JSON.stringify(packet)
        if(worlds&&message.includes('World demo'))seen=true
        if(worlds&&seen&&!entered){
          entered=true
          consoleCommand('remove demo')
          expectLog('Missing or occupied demo').then(()=>c.chat('/leave')).catch(reject)
        }
        if(message.includes('HolaSecond')&&switched&&(!worlds||(entered&&seen))){clearTimeout(timeout);resolve()}
        if(message.includes('HolaFirst')&&!switched){
          switched=true
          setTimeout(()=>{
            if(worlds)consoleCommand('send demo SwitchTester second')
            else if(c.protocolVersion>=766)c.write('chat_command',{command:'server second'})
            else c.chat('/server second')
          },500)
        }
      })
    })
    console.log('Switched',version)
  }finally{c.end()}
}
async function run(){
  const secret=randomBytes(32).toString('hex')
  fs.writeFileSync(path.join(dir,'forwarding.secret'),secret)
  const template=fs.readFileSync(path.join(__dirname,'../config.example.toml'),'utf8')
  for(const [name,port] of [['HolaFirst',39566],['HolaSecond',39567]]){
    const cwd=path.join(dir,name)
    fs.mkdirSync(cwd)
    fs.writeFileSync(path.join(cwd,'forwarding.secret'),secret)
    fs.writeFileSync(path.join(cwd,'config.toml'),template.replace('25566',port).replace('enabled = false','enabled = true').replace('Welcome, {player}!',name))
    const backend=start(path.resolve(process.argv[2]),[],cwd)
    await Promise.race([once(backend.stdout,'data'),once(backend,'exit').then(()=>{throw Error('backend failed')})])
  }
  const config=fs.readFileSync(process.argv[4],'utf8')
    .replace(/^bind = .*$/m,'bind = "127.0.0.1:39565"')
    .replace(/^online-mode = .*$/m,'online-mode = false')
    .replace(/^force-key-authentication = .*$/m,'force-key-authentication = false')
    .replace(/^player-info-forwarding-mode = .*$/m,'player-info-forwarding-mode = "MODERN"')
    .replace(/^login-ratelimit = .*$/m,'login-ratelimit = 0')
    .replace(/\[servers\][\s\S]*?\[advanced\]/,'[servers]\nfirst = "127.0.0.1:39566"\nsecond = "127.0.0.1:39567"\ntry = ["first"]\n[forced-hosts]\n[advanced]')
  if(!config.includes('bind = "127.0.0.1:39565"'))throw Error('Missing local bind')
  if(process.env.HOLA_BRIDGE){
    const folder=path.join(dir,'plugins','holabridge')
    fs.mkdirSync(folder,{recursive:true})
    fs.copyFileSync(process.env.HOLA_BRIDGE,path.join(dir,'plugins','HolaBridge.jar'))
    fs.writeFileSync(path.join(folder,'bridge.properties'),'server=first\ninitial=true\n')
  }
  fs.writeFileSync(path.join(dir,'velocity.toml'),process.env.HOLA_BRIDGE?config.replace('try = ["first"]','try = ["second"]'):config)
  if(worlds){
    const settings=path.join(dir,'plugins','holaworlds')
    fs.mkdirSync(settings,{recursive:true})
    fs.copyFileSync(process.argv[2],path.join(settings,process.platform==='win32'?'holalimbo.exe':'holalimbo'))
    fs.mkdirSync(path.join(settings,'plugins'))
    fs.copyFileSync('dist/Welcome.jar',path.join(settings,'plugins','Welcome.jar'))
    fs.copyFileSync('dist/HolaAPI.jar',path.join(settings,'HolaAPI.jar'))
    fs.writeFileSync(path.join(settings,'config.toml'),template.replace('java_host = ""','java_host = "HolaAPI.jar"'))
    fs.copyFileSync(worlds,path.join(dir,'plugins','HolaWorlds.jar'))
  }
  const proxy=start(process.env.JAVA_HOME?path.join(process.env.JAVA_HOME,'bin','java'):'java',['-Xmx256M','-XX:ActiveProcessorCount=2','-jar',path.resolve(process.argv[3])],dir)
  if(worlds)proxy.stdout.on('data',b=>log+=b)
  proxy.stdout.pipe(process.stdout)
  await new Promise((resolve,reject)=>{
    const timer=setTimeout(()=>reject(Error('Velocity startup timeout')),60000)
    let output=''
    proxy.stdout.on('data',buf=>{
      output=(output+buf).slice(-4096)
      if(output.includes('Listening on /127.0.0.1:39565')){clearTimeout(timer);resolve()}
    })
    proxy.once('exit',()=>{clearTimeout(timer);reject(Error('Velocity exited'))})
  })
  if(proxy.exitCode!==null)throw Error('proxy failed')
  if(worlds){
    await expectLog('Loaded plugin holaworlds')
    consoleCommand('create demo')
    await expectLog('Created demo')
    consoleCommand('create demo')
    await expectLog('Invalid or duplicate name')
    consoleCommand('create other')
    await expectLog('Created other')
    await test('1.20.4')
    consoleCommand('remove other')
    await expectLog('Removed other')
    consoleCommand('remove demo')
    await expectLog('Removed demo')
    consoleCommand('create fresh')
    await expectLog('Created fresh')
    consoleCommand('remove fresh')
    await expectLog('Removed fresh')
    if(log.includes(' ERROR]'))throw Error('Proxy reported an error')
    console.log('OK dynamic world lifecycle')
    return
  }
  for(const version of mc.supportedVersions.slice(mc.supportedVersions.indexOf('1.13.2'))){
    try{await test(version)}catch(e){console.error('Failed',version,e.message);process.exitCode=1}
    await delay(500)
  }
}
run().finally(async()=>{
  const proxy=children[2]
  if(proxy&&proxy.child.exitCode===null){
    proxy.child.stdin.write('end\n')
    await Promise.race([proxy.exit,delay(5000)])
  }
  for(const {child} of children)child.kill()
  await Promise.all(children.map(c=>c.exit))
  fs.rmSync(dir,{recursive:true,maxRetries:3})
})
