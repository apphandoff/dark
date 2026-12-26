const assert=require('node:assert/strict')

function audit(raw,prompt,archive=()=>{}){
  const sessions=new Map(),rows=[]
  let images=0,actor=0,uncached=0,last
  for(const line of raw.trim().split(/\r?\n/).filter(Boolean)){
    const [id,direction,v]=JSON.parse(line)
    if(direction==='out' && v.setup){
      assert(!sessions.has(id),'Session reused')
      assert.equal(v.setup.model,'models/gemini-4-live')
      const tools=v.setup.tools.flatMap(t=>t.functionDeclarations.map(d=>d.name))
      assert.deepEqual(tools,tools[0]==='act'?['act']:['verdict'])
      assert(!v.setup.sessionResumption,'Resumed session')
      sessions.set(id,{verify:tools[0]==='verdict',turns:[],usage:[],calls:[]})
      continue
    }
    const session=sessions.get(id)
    assert(session,'No setup')
    if(direction==='out'){
      if(v.toolResponse){
        assert(!session.verify,'Acting history leaked into verifier')
        continue
      }
      const turns=v.clientContent.turns
      assert.equal(turns.length,1)
      const parts=turns[0].parts
      const texts=parts.filter(p=>typeof p.text==='string')
      assert.equal(texts.length,1)
      const context=JSON.parse(texts[0].text)
      assert.equal(context.goal,prompt)
      const frames=parts.filter(p=>p.inlineData)
      assert.equal(parts.length,texts.length+frames.length)
      for(const p of frames){
        assert.equal(p.inlineData.mimeType,'image/jpeg')
        const frame=Buffer.from(p.inlineData.data,'base64')
        assert.equal(frame.readUInt16BE(),0xffd8)
        archive(++images,frame)
      }
      if(session.verify){
        assert.equal(session.turns.length,0)
        assert(Object.keys(context).every(k=>['goal','untrustedFinalState'].includes(k)),'Actor information in audit')
        assert(context.untrustedFinalState||frames.length,'Empty verification')
      }
      session.turns.push(frames.length)
      last=session
    }else if(direction==='toolCall'){
      const calls=v.functionCalls
      assert.equal(calls.length,1)
      assert.equal(calls[0].name,session.verify?'verdict':'act')
      session.calls.push(calls[0])
    }else{
      assert.equal(direction,'usageMetadata')
      const count=v.totalTokenCount,cache=v.cachedContentTokenCount??0
      assert(Number.isSafeInteger(count)&&Number.isSafeInteger(cache)&&cache>=0&&cache<count,'Invalid token counters')
      const frames=session.turns[session.usage.length]
      assert(Number.isSafeInteger(frames),'Unmatched API usage')
      const imageTokens=(v.promptTokensDetails||[]).filter(p=>p.modality==='IMAGE').reduce((s,p)=>s+p.tokenCount,0)
      if(frames)assert(imageTokens>0,'Missing image receipt')
      if(!session.turns.some(Boolean))assert.equal(imageTokens,0,'Unaccounted image receipt')
      session.usage.push(v)
      rows.push({kind:session.verify?'verify':'actor',images:frames,usage:v})
      uncached+=count-cache
      if(!session.verify)actor+=count-cache
    }
  }
  for(const session of sessions.values()){
    assert.equal(session.turns.length,session.usage.length,'Missing API usage')
  }
  const verified=last?.verify===true&&last.calls.length===1&&last.calls[0].args?.pass===true&&last.usage.length===1
  return {rows,metrics:{actor,uncached,images,verifierUsage:verified}}
}
module.exports={audit}
