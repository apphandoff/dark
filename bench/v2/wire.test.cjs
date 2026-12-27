const {audit}=require('./wire.cjs')
const assert=require('node:assert/strict')
const run=(pass=true,state={goal:'draft',untrustedFinalState:'saved'})=>{
  const setup=name=>({setup:{model:'models/gemini-4-live',tools:[{functionDeclarations:[{name}]}]}})
  const content=ctx=>({clientContent:{turns:[{parts:[{text:JSON.stringify(ctx)}]}]}})
  return [[1,'out',setup('act')],[1,'out',content({goal:'draft',view:1})],
    [1,'toolCall',{functionCalls:[{name:'act',args:{done:true}}]}],
    [1,'usageMetadata',{totalTokenCount:5588,cachedContentTokenCount:2048}],
    [2,'out',setup('verdict')],[2,'out',content(state)],
    [2,'toolCall',{functionCalls:[{name:'verdict',args:{pass}}]}],
    [2,'usageMetadata',{totalTokenCount:2691}]]
}
const read=packets=>audit(packets.map(p=>JSON.stringify(p)).join('\n'),'draft').metrics
assert.deepEqual(read(run()),{images:0,actor:3540,uncached:6231,verifierUsage:true,totalTokens:8279,videoFrames:0,audioWaits:0})
assert.equal(read(run(false)).verifierUsage,false)
assert.throws(()=>read(run().slice(0,-1)),/Missing API usage/)
assert.throws(()=>read(run(true,{goal:'draft',recent:['saved']})),/Actor information/)
const hidden=run()
hidden[3][2].promptTokensDetails=[{modality:'IMAGE',tokenCount:1100}]
assert.throws(()=>read(hidden),/Image receipt without video/)
const picture=run()
picture[1][2].clientContent.turns[0].parts.push({inlineData:{mimeType:'image/jpeg',data:'/9j/2Q=='}})
assert.throws(()=>read(picture),/Duplicate inline/)
const live=run()
live.splice(5,0,[2,'out',{realtimeInput:{video:{mimeType:'image/jpeg',data:'/9j/2Q=='}}}])
assert.equal(read(live).videoFrames,1)
live[8][2].promptTokensDetails=hidden[3][2].promptTokensDetails
live[6][2]={realtimeInput:{text:JSON.stringify({goal:'draft',untrustedFinalState:'saved'})}}
assert.equal(read(live).videoFrames,1)

const delayed=run()
delayed.splice(1,0,[1,'out',{realtimeInput:{video:{mimeType:'image/jpeg',data:'/9j/2Q=='}}}])
delayed.splice(5,0,delayed[2],delayed[3],[1,'usageMetadata',{totalTokenCount:3853,promptTokensDetails:[{modality:'IMAGE',tokenCount:255}]}])
assert.equal(read(delayed).videoFrames,1)
assert.equal(read(delayed).images,1)
const blind=run(true,{goal:'draft'})
blind.splice(5,0,[2,'out',{realtimeInput:{video:{mimeType:'image/jpeg',data:'/9j/2Q=='}}}])
assert.equal(read(blind).verifierUsage,false)
