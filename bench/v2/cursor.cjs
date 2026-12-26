exports.measurement=(raw,agentCode,error)=>{
  const csv=raw.trim().split(/\r?\n/).slice(1).map(line=>line.split(',').map(Number))
  if(!csv.length||csv.some(row=>row.length!==4||row.some(v=>!Number.isFinite(v)))){
    return {agentCode,eligible:false,error:error||'No valid cursor evidence'}
  }
  const [,x,y]=csv[0]
  const maxDelta=csv.reduce((max,[,u,v])=>Math.max(max,Math.hypot(u-x,v-y)),0)
  const foreground=csv.every(row=>row[3]===1)
  const result={agentCode,cursorSamples:csv.length,maxDelta,foreground,durationMs:csv.at(-1)[0]}
  if(error||!foreground)Object.assign(result,{eligible:false,error:error||'Observer lost foreground'})
  return result
}
