const fs=require('fs'), path=require('path')
const read=p=>fs.readFileSync(p,'utf8').replace(/^\uFEFF/,'').trim()
for(const root of process.argv.slice(2)){
 for(const run of fs.readdirSync(root)){
 const dir=path.join(root,run),events=path.join(dir,'live/events.jsonl')
 if(!fs.existsSync(events)||!fs.existsSync(path.join(dir,'run.txt')))continue
 const data=read(events).split(/\r?\n/).filter(Boolean).flatMap(s=>{
    try{return [JSON.parse(s)]}catch(error){
      const parts=s.split(/(?<=})(?=\{"data":)/)
      if(parts.length<2)throw error
      console.warn(run,'recovered adjacent records')
      return parts.map(v=>JSON.parse(v))
    }
 })
 const base=Number(read(path.join(dir,'run.txt')).match(/launch_ms=(\d+)/)[1])
 const pick=e=>data.filter(r=>r.event===e)
 const times=rows=>rows.map(r=>r.ms-base)
 const gaps=t=>t.slice(1).map((v,i)=>v-t[i])
 const inputs=pick('geminiCall').filter(r=>['input','clicks'].includes(r.data.name))
 const steps=pick('step'),aim=pick('aim')
 const windowMouse=aim.some(r=>r.data.posted)
 const points=path.join(dir,'live/posted.csv')
 const posted=fs.existsSync(points)
 const csv=posted?points:path.join(dir,'mouse.csv')
 const samples=(!posted&&windowMouse)||!fs.existsSync(csv)?[]:read(csv).split(/\r?\n/).slice(1).filter(Boolean).map(l=>{
   const p=l.split(',').map(Number)
   if(posted)p[0]-=base*1000
   return p
 })
 const end=times(steps),start=steps.map((r,i)=>Math.round(end[i]-r.data.elapsedUs/1000))
 const views=data.filter(r=>['captured','frameWritten','initialTurnWritten'].includes(r.event))
 const effects=steps.map((r,i)=>{
   const {from,to,op,ok,frame,frameAgeMs}=r.data
   const [vx,vy]=from&&to?[to[0]-from[0],to[1]-from[1]]:[0,0],len=Math.hypot(vx,vy)
   const path=samples.filter(p=>p[0]/1000>=start[i] && p[0]/1000<=end[i])
   const extra=len&&path.length?Math.max(0,...path.map(([,x,y])=>((x-to[0])*vx+(y-to[1])*vy)/len)):null
   return {op,ok,lostTarget:r.data.lostTarget,frame,frameAgeMs,ms:r.data.elapsedUs/1000,to,overshootAlongEndpointPx:extra==null?null:+extra.toFixed(1)}
 })
 const out={run,launchMs:base,instruction:pick('instruction')[0]?.data,modelInputsMs:times(inputs),decisionGapsMs:gaps(times(inputs)),stepStartMs:start,stepGapsMs:gaps(start),idleBetweenStepsMs:start.slice(1).map((v,i)=>v-end[i]),effects,physicalEndpointErrorPx:aim.filter(r=>r.data.actual).map(({data:d})=>Math.hypot(...d.actual.map((v,i)=>v-d.matched[i]))),frameGapsMs:gaps(times(views)),modelDisplay:pick('geminiCall').filter(r=>r.data.name==='display').map(r=>r.data.args.text),lastUsage:pick('usage').at(-1)?.data.totalTokenCount}
 const hand=pick('hand')
 out.modelFeedback=pick('modelFeedback').map(({ms,data})=>{
    const panel=pick('overlay').find(r=>r.ms>=ms&&r.ms-ms<1450)
    return {atMs:ms-base,...data,feedbackPillMs:panel?panel.ms-ms:null}
 })
 out.gripSamples=pick('outgoing').flatMap(({data})=>(data.toolResponse?.functionResponses??[]).filter(r=>r.response?.grip).map(r=>({id:r.id,revision:r.response.screenRevision,...r.response.grip})))
 out.decisionTimeouts=pick('decisionTimeout').map(({ms,data})=>({atMs:ms-base,...data}))
 out.trialCutoff=pick('trialCutoff').at(-1)?.data
 out.retiredViews=pick('retiredView').map(({ms,data})=>({atMs:ms-base,...data}))
 const tickets=new Map(pick('view').map(({data})=>[data.view,data.frame]))
 for(const {data} of pick('imageResponseWritten'))if(data.view!=null)tickets.set(data.view,data.frame)
 for(const {data} of pick('outgoing')){
   const receipt=data.toolResponse?.functionResponses?.[0]?.response
   if(receipt?.view!=null&&receipt?.screen?.videoFrameSent!=null)tickets.set(receipt.view,receipt.screen.videoFrameSent)
 }
 out.modelReplies=pick('modelReply').map(({ms,data})=>({atMs:ms-base,...data}))
 out.windowContacts=aim.filter(r=>r.data.posted).map(r=>r.data.posted)
 out.directAim=pick('directAim').map(({ms,data})=>({atMs:ms-base,...data}))
 out.lostTargets=pick('lostTrack').map(({ms,data})=>({atMs:ms-base,...data}))
 const contactTimes=aim.filter(r=>['click','hold','double','drag','scroll'].includes(r.data.op)).map(r=>r.ms-Math.round((r.data.sinceContactUs||0)/1000))
 out.contactGapsMs=gaps(contactTimes)
 if(posted){
    let mask=0, downs=new Map()
    out.buttonEdges=[]
    for(const [us,x,y,buttons] of samples){
       for(const button of [1,2,4])if((buttons^mask)&button){
          const down=!!(buttons&button)
          out.buttonEdges.push({us,x,y,button,down,heldUs:!down&&downs.has(button)?us-downs.get(button):undefined})
          if(down)downs.set(button,us)
          else downs.delete(button)
       }
       mask=buttons
    }
    out.downGapsUs=gaps(out.buttonEdges.filter(e=>e.down).map(e=>e.us))
    out.finalPostedButtons=mask
    out.pointerSamples=samples.length
 }
 out.repaintMs=pick('repaint').map(r=>r.data.resultUs/1000)
 out.promptTokens=pick('usage').map(r=>r.data.promptTokenCount)
 out.reportedPromptTotal=out.promptTokens.reduce((sum,n)=>sum+n,0)
 out.promptBreakdown=pick('usage').map(({data:u})=>{
    const parts=u.promptTokensDetails??[]
    return {prompt:u.promptTokenCount,parts,unclassified:u.promptTokenCount-parts.reduce((s,p)=>s+p.tokenCount,0),cachedWithinPrompt:u.cachedContentTokenCount??0}
 })
 out.missingUsage=pick('usageMissing').map(r=>r.data)
 out.unchangedVideoSkipped=pick('unchangedVideo').length
 out.stepTimeUs=steps.reduce((s,r)=>s+r.data.elapsedUs,0)
 out.imageTokens=pick('usage').map(r=>r.data.promptTokensDetails?.find(x=>x.modality==='IMAGE')?.tokenCount)
 out.firstDecisionMs=inputs.length?inputs[0].ms-pick('instruction')[0]?.ms:null
 out.firstContactMs=contactTimes.length?contactTimes[0]-pick('instruction')[0]?.ms:null
 out.videoWriteGapsMs=gaps(times(pick('frameWritten')))
 out.toolImageGapsMs=gaps(times(pick('imageResponseWritten')))
 out.decisionWaits=[]
 let sent
 for(const row of data){
    if(row.event==='initialTurnWritten'||row.event==='imageResponseWritten')sent=row
    else if(sent&&['geminiCall','feedbackCall','modelOutputStarted'].includes(row.event)){
       out.decisionWaits.push({frame:sent.data.frame,fromMs:sent.ms-base,untilMs:row.ms-base,waitMs:row.ms-sent.ms,received:row.data.name??row.event})
       sent=null
    }
 }
 out.totalDecisionWaitMs=out.decisionWaits.reduce((n,r)=>n+r.waitMs,0)
 out.handoffs=pick('imageResponseWritten').filter(e=>e.us!=null).map(e=>{
   const frame=e.data.frame
   const captured=pick('decisionCapture').find(c=>c.data.frame===frame&&c.data.revision===e.data.revision)
   const next=data.find(r=>r.us>e.us&&['geminiCall','feedbackCall','modelOutputStarted'].includes(r.event))
   const hand=pick('hand').filter(h=>h.us<e.us).at(-1)
   const call=pick('geminiCall').filter(c=>c.us<e.us).at(-1)
   const prior=hand&&hand.data.call===call?.data.id?hand:null
   const capture=captured?.data
   const step=next&&steps.find(s=>s.data.call===next.data.id&&s.data.receivedToFirstInputUs!=null)
   const last=prior&&steps.filter(s=>s.data.call===call.data.id&&s.data.receivedToLastInputUs!=null).at(-1)
   const contact=last?call.us+last.data.receivedToLastInputUs:null
   const nextContact=step?next.us+step.data.receivedToFirstInputUs:null
   const phase=capture&&prior?e.us-prior.us-capture.queueUs-capture.sampleUs-capture.encodeUs-e.data.receiptAndPrepareUs-e.data.imageWriteUs:null
   return {frame,afterCall:call?.data.id,contactToHandEndUs:contact!=null?prior.us-contact:null,handToWireUs:prior?e.us-prior.us:null,capture,receiptAndPrepareUs:e.data.receiptAndPrepareUs,imageWriteUs:e.data.imageWriteUs,otherHandoffUs:phase,wireToFirstOutputUs:next?next.us-e.us:null,output:next?.event,receiptToInputUs:step?.data.receivedToFirstInputUs??null,contactToContactUs:contact!=null&&nextContact!=null?nextContact-contact:null}
 })
 out.localStream=pick('localStream').map(r=>r.data)
 out.tracks=pick('motion').map(r=>r.data)
 out.pointerReturns=pick('returnPointer').map(r=>r.data)
 out.rounds=inputs.map(({data,ms},i)=>{
    const h=hand.find(h=>h.data.call===data.id)
    const f=pick('outgoing').find(e=>e.data.toolResponse?.functionResponses?.[0]?.id===data.id)
    const frame=f?.data.toolResponse.functionResponses[0].response.screen?.videoFrameSent
    const reply=pick('imageResponseWritten').find(e=>e.data.frame===frame)
    const next=pick('geminiCall').find(e=>e.ms>ms)
    return {id:data.id,view:data.args?.view,sourceFrame:tickets.get(data.args?.view),callMs:ms-base,handMs:h?h.ms-ms:null,feedbackFrame:frame??null,feedbackMs:reply&&h?reply.ms-h.ms:null,nextDecisionMs:reply&&next?next.ms-reply.ms:null,handError:h?.data.result.error??null,rejected:f?.data.toolResponse.functionResponses[0].response.reason??null}
 })
 if(steps.some(s=>s.data.call))out.dispatch=inputs.map(({data})=>{
   const batch=steps.filter(r=>r.data.call===data.id).map(r=>r.data)
   const first=batch.find(s=>s.receivedToFirstPointerUs!=null)
   const down=batch.find(s=>s.receivedToDownUs!=null)
   return {id:data.id,firstStep:first?.index??null,queueUs:batch[0]?.receivedToQueueUs??null,workerUs:batch[0]?.receivedToWorkerUs??null,firstPointerUs:first?.receivedToFirstPointerUs??null,downUs:down?.receivedToDownUs??null,upUs:batch.find(s=>s.receivedToUpUs!=null)?.receivedToUpUs??null,scrollUs:batch.find(s=>s.receivedToScrollUs!=null)?.receivedToScrollUs??null}
 })
 fs.writeFileSync(path.join(dir,'timing.json'),JSON.stringify(out,null,2))
 console.log(run,JSON.stringify({...out,effects:effects.map(e=>[e.op,e.ms,e.ok,e.overshootAlongEndpointPx])}))
 }
}
