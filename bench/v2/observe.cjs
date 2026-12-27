const fs = require('node:fs')
const path = require('node:path')
const http = require('node:http')
const {spawn,spawnSync} = require('node:child_process')
const {randomInt, randomUUID} = require('node:crypto')
const {once} = require('node:events')
const {setTimeout: delay} = require('node:timers/promises')
const [mode, cache, root] = process.argv.slice(2)
const {WebSocket, WebSocketServer} = require(path.join(cache,'node_modules','ws'))
const dir = path.join(root,'results','v2',mode+'-'+randomUUID())
const file = name => path.join(dir,name)
const save = (name,value) => fs.writeFileSync(file(name),JSON.stringify(value,null,2))
fs.mkdirSync(dir,{recursive:true})
console.log(dir)
fs.copyFileSync(path.join(cache,'imports.txt'),file('imports.txt'))
const choose = (n,pool) => Array.from({length:n},()=>pool.splice(randomInt(pool.length),1)[0])
const names = mode==='canvas' ? choose(3,'sales shop mail order desk stock store pack queue cache data client server inbox web api cloud code build ship'.split(' ')) : choose(8,'laundry gardening banking shopping cleaning invoices receipts backup recycling ironing repairs supplies groceries tickets posters permits payroll reports taxes reservations errands deliveries'.split(' '))
const complete = choose(3,[...names])
const prompt = mode==='canvas' ? 'draw a flow diagram with three labeled boxes connected by arrows in order '+names.join(' then ') : 'add these eight separate todos in this order '+names.join(' ')+' and mark only '+complete.join(' and ')+' complete'
if(mode!=='profile')save('task.json',{prompt,names,complete:mode==='todo'?complete:undefined})
const listen = async server => {
  server.listen(0,'127.0.0.1')
  await once(server,'listening')
  return server.address().port
}
const tick = Date.now()
let probes, host, agent, relay, site, link, poll, agentCode, fatal
const check = () => {
  if(fs.existsSync(file('failure')))throw Error(fs.readFileSync(file('failure'),'utf8'))
  if(host && host.exitCode!==null)throw Error('Surface stopped')
  if(fatal)throw Error(fatal)
}
const until = async (fn,ms) => {
  const end=Date.now()+ms
  while(Date.now()<end){check();const result=await fn();if(result)return result;await delay(50)}
  throw Error('Deadline '+ms)
}
async function connection(url) {
  const ws=new WebSocket(url)
  await once(ws,'open')
  let id=0
  const queue=new Map()
  ws.on('message',data=>{
    const v=JSON.parse(data)
    if(queue.has(v.id)){queue.get(v.id)(v);queue.delete(v.id)}
  })
  ws.on('error',err=>fatal=String(err))
  const call=(method,params={})=>new Promise((resolve,reject)=>{
    const sent=++id
    const timer=setTimeout(()=>reject(Error('Observer timed out '+method)),5000)
    queue.set(sent,v=>{clearTimeout(timer); v.error?reject(Error(JSON.stringify(v.error))):resolve(v.result)})
    ws.send(JSON.stringify({id:sent,method,params}))
  })
  return {ws,call}
}
const tag = (v,keys) => Object.fromEntries(keys.map(k=>[k,v[k]]))
const log = (name,v)=>fs.appendFileSync(file(name),JSON.stringify({ms:Date.now()-tick,...v})+'\n')
let steps=[], lastState, commands=[], pending=[], bad=[], repeats=0
function proxy(url) {
  relay=new WebSocketServer({port:0,host:'127.0.0.1',path:new URL(url).pathname})
  relay.on('connection',down=>{
    const up=new WebSocket(url)
    const waiting=[]
    up.on('open',()=>waiting.forEach(v=>up.send(v)))
    down.on('message',raw=>{
      const s=raw.toString(), {id,method,params={}}=JSON.parse(s)
      if(!/^(Input\.dispatch(Mouse|Key)Event|DOMSnapshot\.captureSnapshot|Accessibility\.get\w+|Page\.get\w+|DOM\.get\w+|DOM\.describeNode|DOM\.querySelector(All)?|DOM\.requestNode|DOM\.enable|Page\.enable|Accessibility\.enable|Emulation\.setFocusEmulationEnabled)$/.test(method)){
        fatal='Unexpected CDP request '+method
        down.close();return
      }
      if(method.startsWith('Input.')){
        log('input.jsonl',{id,method,params})
        if(params.type!=='mouseMoved')pending.push(params)
      }
      if(up.readyState===1)up.send(s)
      else waiting.push(s)
    })
    up.on('message',raw=>{
      if(down.readyState!==1)return
      const bytes=raw.toString()
      if(mode==='todo' && bytes.includes('"documents"')){
        const view=JSON.parse(bytes).result
        if(view?.documents)observe(readback(view))
      }
      down.send(bytes)
    })
    down.on('close',()=>up.close())
    up.on('close',()=>down.close())
    down.on('error',e=>fatal=String(e))
    up.on('error',e=>fatal=String(e))
  })
}
function readback({documents,strings}){
  const n=documents[0].nodes
  const text=i=>strings[i]||''
  const tags=n.nodeName.map(text)
  const checked=new Set(n.inputChecked?.index||[])
  const attrs=(i,key)=>{
    const a=n.attributes[i].map(text)
    for(let k=0;k<a.length;k+=2)if(a[k]===key)return a[k+1]
  }
  const under=(j,i)=>{for(;j>0;j=n.parentIndex[j])if(j===i)return true;return false}
  const rows=[]
  let draft=null
  for(let i=0;i<tags.length;i++){
    if(tags[i]==='INPUT' && attrs(i,'class')==='new-todo'){
      const k=n.inputValue?.index?.indexOf(i)??-1
      draft=k<0?'':text(n.inputValue.value[k])
    }
    if(tags[i]==='LI' && attrs(i,'data-id')){
      const title=n.nodeValue.map((s,j)=>tags[j]==='#text'&&under(j,i)?text(s):'').join('').trim()
      const completed=[...checked].some(j=>under(j,i))
      rows.push({title,completed})
    }
  }
  return {draft,rows}
}
function observe(view){
  const state=JSON.stringify(view)
  if(!pending.length && state===lastState)return
  log('states.jsonl',{view,input:pending})
  if(lastState && pending.length){
    const key=JSON.stringify([lastState,pending.map(p=>tag(p,['type','key','text','x','y','button']))])
    if(lastState===state){
      if(bad.includes(key))repeats++
      bad.push(key)
    }else steps.push(view)
    commands.push(key)
  }
  lastState=state
  pending=[]
}
async function run(){
  let url='https://excalidraw.com/'
  if(mode!=='canvas'){
    const manifest=require('./todo.json')
    site=http.createServer((req,res)=>{
      const name=req.url==='/'?'index.html':req.url.slice(1)
      if(!Object.hasOwn(manifest,name)){res.writeHead(404);res.end();return}
      res.writeHead(200,{'Content-Type':({'.js':'text/javascript','.css':'text/css','.html':'text/html'})[path.extname(name)],'Content-Security-Policy':"default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'"})
      fs.createReadStream(path.join(cache,'todo',name)).pipe(res)
    })
    url='http://127.0.0.1:'+await listen(site)+'/'
  }
  const temp=http.createServer()
  const port=await listen(temp)
  await new Promise(resolve=>temp.close(resolve))
  host=spawn(path.join(cache,'Workbench.exe'),[url,dir,String(port)],{windowsHide:false})
  const hwnd=await until(()=>fs.existsSync(file('hwnd'))&&fs.readFileSync(file('hwnd'),'utf8').trim(),25000)
  const page=await until(async()=>{
    const pages=await (await fetch('http://127.0.0.1:'+port+'/json/list')).json()
    return pages.find(p=>p.type==='page'&&p.url===url)
  },5000)
  if(!/^[a-zA-Z0-9-]+$/.test(page.id))throw Error('Invalid page')
  const ws='ws://127.0.0.1:'+port+'/devtools/page/'+page.id
  link=await connection(ws)
  const snapshot=()=>link.call('DOMSnapshot.captureSnapshot',{computedStyles:[]})
  const photo=async name=>fs.writeFileSync(file(name),Buffer.from((await link.call('Page.captureScreenshot',{format:'png'})).data,'base64'))
  await until(async()=>{
    const d=await snapshot()
    return mode==='canvas'?d.documents[0].nodes.nodeName.some(i=>d.strings[i]==='CANVAS'):readback(d).draft===''
  },15000)
  const resources=(await link.call('Page.getResourceTree')).frameTree.resources
  const scripts=resources.filter(r=>r.type==='Script').map(r=>new URL(r.url).pathname).sort()
  save('fixture.json',{scripts,viewport:[960,840]})
  await photo('before.png')
  if(mode==='todo')observe(readback(await snapshot()))
  const env={...process.env,DARK_TARGET_PID:String(host.pid),DARK_TARGET_HWND:hwnd,DARK_TRACE:file('live')}
  for(const k of ['DARK_TEXT','DARK_MIC','DARK_CDP_WS','DARK_UIA_PROFILE','DARK_TRIAL_STOP'])delete env[k]
  if(mode==='profile')env.DARK_UIA_PROFILE='1'
  else{
    proxy(ws)
    await once(relay,'listening')
    env.DARK_TEXT=prompt
    env.DARK_CDP_WS='ws://127.0.0.1:'+relay.address().port+new URL(ws).pathname
  }
  check()
  delete env.DARK_IDLE_PROBE
  if(mode==='todo')env.DARK_IDLE_PROBE='1'
  probes=require('./watch.cjs').watch(root,file)
  const fd=fs.openSync(file('debugger.log'),'w')
  try{
    agent=spawn(probes.cdb,probes.args,{cwd:root,env,windowsHide:true,stdio:['ignore',fd,fd]})
  }finally{fs.closeSync(fd)}
  const running=onceWithChecks(agent)
  if(mode==='todo'){
    await until(()=>agent.exitCode!==null||fs.existsSync(file('live/probe')),30000)
    if(agent.exitCode===null){
      const start=Date.now()
      const samples=[]
      while(Date.now()-start<5000&&agent.exitCode===null){
        check()
        await photo('idle-'+samples.length+'.png')
        samples.push(Date.now())
        await delay(190)
      }
      save('idle.json',{start,end:Date.now(),samples})
      fs.writeFileSync(file('live/resume'),'')
    }
  }
  const code=await running
  agentCode=code
  check()
  await photo('after.png')
  if(mode==='todo'){
    const final=readback(await snapshot())
    observe(final)
    const stored=await link.call('DOMStorage.getDOMStorageItems',{storageId:{securityOrigin:new URL(url).origin,isLocalStorage:true}})
    const saved=JSON.parse(stored.entries.find(row=>row[0]==='todos-vanillajs')?.[1]||'[]').map(v=>tag(v,['title','completed']))
    const expected=names.map(title=>({title,completed:complete.includes(title)}))
    const correct=JSON.stringify(expected)===JSON.stringify(final.rows) && !final.draft && JSON.stringify(expected)===JSON.stringify(saved)
    save('readback.json',{expected,final,saved,correct,transitions:steps.length,commands:commands.length,repeats})
  }
}
async function onceWithChecks(child){
  const since=Date.now()
  poll=setInterval(()=>{
    try{check();if(Date.now()-since>225000)throw Error('Observer deadline')}
    catch(e){fatal=String(e);child.kill()}
  },12)
  const [exit]=await once(child,'exit')
  clearInterval(poll)
  return exit
}
function score(){
  const raw=fs.existsSync(file('cursor.csv'))?fs.readFileSync(file('cursor.csv'),'utf8'):''
  const result=require('./cursor.cjs').measurement(raw,agentCode,fatal)
  const {maxDelta}=result
  try{
    result.cursorMutatorCalls=require('./watch.cjs').verifyWatch(fs.readFileSync(file('debugger.log'),'utf8'),probes.addresses)
  }catch(e){
    result.watchError=e.message
    result.eligible=false
  }
  if(mode!=='profile'){
    try{
      const raw=fs.readFileSync(file('live/wire.jsonl'),'utf8')
      const {rows,metrics}=require('./wire.cjs').audit(raw,prompt,(i,data)=>{
        fs.writeFileSync(file('live/window-'+String(i).padStart(3,'0')+'.jpg'),data)
      })
      fs.writeFileSync(file('live/usage.jsonl'),rows.map(r=>JSON.stringify(r)).join('\n')+'\n')
      Object.assign(result,metrics)
    }catch(e){
      result.auditError=e.message.slice(0,140)
      result.eligible=false
    }
    if(!fatal&&mode==='canvas'){
      const grade=spawnSync(path.join(root,'target/v2/ocr/Scripts/python.exe'),[path.join(__dirname,'rubric.py'),dir],{stdio:'inherit',windowsHide:true})
      const visual=JSON.parse(fs.readFileSync(file('visual.json'),'utf8'))
      result.exactLabels=Object.keys(visual.nodes).filter(k=>visual.nodes[k].length===1)
      result.connectors=visual.connectors
      result.correct=grade.status===0 && visual.correct
      result.workflow=result.agentCode===0&&result.correct&&result.actor>0&&result.videoFrames>0&&result.verifierUsage
      result.eligible=result.workflow&&result.foreground&&maxDelta===0
    }
    if(!fatal&&mode==='todo'){
      const read=JSON.parse(fs.readFileSync(file('readback.json'),'utf8'))
      const required=2*names.length+complete.length
      Object.assign(result,{correct:read.correct,transitions:read.transitions,repeats:read.repeats,actorAverage:result.actor/required,average:result.uncached/required})
      const blink=spawnSync('python',[path.join(__dirname,'blink.py'),dir],{encoding:'utf8',windowsHide:true})
      if(blink.status===0)Object.assign(result,JSON.parse(blink.stdout))
      result.workflow=result.agentCode===0&&read.correct&&read.transitions>=required&&read.repeats===0&&result.actor>0&&result.verifierUsage&&result.videoFrames>=2&&result.totalTokens<=65000
      result.eligible=result.workflow&&result.idleFrames===0&&result.blinks>=2&&result.idleMs>=5000&&result.audioWaits===0
    }
  }
  if(mode!=='profile')result.eligible=!!(result.eligible && result.foreground && maxDelta===0 && result.cursorMutatorCalls===0 && result.audioWaits===0 && result.totalTokens<=65000 && result.images>0 && !result.auditError)
  save('score.json',result)
  console.log(JSON.stringify(result))
  if(result.eligible===false||result.agentCode!==0||!result.foreground)process.exitCode=1
}
run().catch(e=>{fatal=e.message;console.error(fatal);process.exitCode=1}).finally(async()=>{
  clearInterval(poll)
  if(agent&&agent.exitCode===null)agent.kill()
  link?.ws.terminate()
  relay?.clients.forEach(v=>v.terminate())
  relay?.close()
  site?.close()
  fs.writeFileSync(file('stop'),'')
  if(host && host.exitCode===null){
    await Promise.race([once(host,'exit'),delay(1400,null,{ref:false})])
    if(host.exitCode===null)host.kill()
  }
  try{score()}catch(e){console.error(e.message);process.exitCode=1}
})
