const assert=require('node:assert/strict')
const {execFileSync}=require('node:child_process')
const path=require('node:path')
const fs=require('node:fs')

exports.watch=(root,file)=>{
  const cdb=process.env.DARK_CDB||path.join(root,'target/v2/debugger/amd64/cdb.exe')
  if(!fs.existsSync(cdb))throw Error('Set DARK_CDB to Microsoft x64 cdb.exe')
  const addresses=JSON.parse(execFileSync('python',['-c',"import ctypes as c,json; print(json.dumps({k:format(c.cast(getattr(c.windll.user32,k),c.c_void_p).value,'x') for k in ['SendInput','SetCursorPos','SetPhysicalCursorPos','mouse_event']}))"],{encoding:'utf8',windowsHide:true}))
  const points=[...new Set(Object.values(addresses))]
  const commands=points.map(p=>'bp '+p).concat('bl','g','.lastevent','q').join(';')
  fs.writeFileSync(file('probes.json'),JSON.stringify(addresses))
  return {cdb,addresses,args:['-y','.','-c',commands,path.join(root,'dark.exe')]}
}
exports.verifyWatch=(trace,addresses)=>{
  const text=trace.replaceAll(String.fromCharCode(96),'')
  const user32=/^ModLoad:\s+([a-f0-9]+)\s+([a-f0-9]+)\s+.*\\user32\.dll\s*$/im.exec(text)
  assert(user32,'Missing user32 target module')
  const armed=[...text.matchAll(/^\s*\d+ e ([a-f0-9]+)/gim)].map(m=>parseInt(m[1],16))
  for(const [name,address] of Object.entries(addresses)){
    const a=parseInt(address,16)
    assert(a>=parseInt(user32[1],16)&&a<parseInt(user32[2],16)&&armed.includes(a),'Unobserved '+name)
  }
  assert(!/breakpoint \d+ hit|unable to insert breakpoint|breakpoint.*failed/i.test(text),'Cursor breakpoint or instrumentation failure')
  assert(/^Last event: .*Exit process .*, code 0\s*$/im.test(text),'Missing successful observed process exit')
  return 0
}
