(()=>{
'use strict'
const c=document.querySelector('canvas'),ctx=c.getContext('2d',{alpha:false}),again=document.querySelector('button')
const {PI,sin,cos,sqrt,hypot,abs,min,max,atan2,floor,round}=Math,TAU=PI*2,rand=Math.random
const mode=location.hash.slice(1)||'orbit',ids=['orbit','current','port','citadel','pulse'],index=ids.indexOf(mode)
const [title,sub,rule,accent,sky,sea]=[
 ['Starfall','Precision','Click the glowing cores of the moving comets','#ffbf58','#150f32','#49245f'],
 ['Undertow','Steering','Drag the pearl along the glowing current to the other shell','#4cf5cd','#041727','#06495a'],
 ['Air freight','Placement','Drag each crate to the matching colored landing pad','#ffd766','#182438','#4c6581'],
 ['Night watch','Tactics','Click red raiders before they reach the city   ·   Protect blue allies','#ff8061','#151428','#563150'],
 ['Phase shift','Reflex','Hold the disc when the needle enters green   ·   Release in pink','#c1f660','#091720','#182535']
][index]
let scale,ox,oy
function size(){c.width=innerWidth*devicePixelRatio;c.height=innerHeight*devicePixelRatio;scale=min(c.width/1440,c.height/810);ox=(c.width-scale*1440)/2;oy=(c.height-scale*810)/2}
size();addEventListener('resize',size)
function fill(col){ctx.fillStyle=col;ctx.fill()}
function box(x,y,w,h,r,col){ctx.beginPath();ctx.roundRect(x,y,w,h,r);fill(col)}
function dot(x,y,r,col){ctx.beginPath();ctx.arc(x,y,max(.01,r),0,TAU);fill(col)}
function arc(x,y,r,a,b,col,w=1){ctx.beginPath();ctx.arc(x,y,r,a,b);ctx.lineWidth=w;ctx.strokeStyle=col;ctx.stroke()}
function line(pts,col,w=1){ctx.beginPath();for(const p of pts)ctx.lineTo(...p);ctx.strokeStyle=col;ctx.lineWidth=w;ctx.stroke()}
function poly(pts,col){ctx.beginPath();for(const p of pts)ctx.lineTo(...p);ctx.closePath();fill(col)}
function ring(x,y,r,col,w=1){arc(x,y,r,0,TAU,col,w)}
function glow(x,y,r,col){const g=ctx.createRadialGradient(x,y,0,x,y,r);g.addColorStop(0,col);g.addColorStop(1,col.slice(0,7)+'00');dot(x,y,r,g)}
function label(s,x,y,n,col='#fff',a='left',weight=600,mono=false){ctx.font=weight+' '+n+'px '+(mono?'Consolas':'"Segoe UI"');ctx.textAlign=a;ctx.textBaseline='middle';ctx.fillStyle=col;ctx.fillText(s,x,y)}
function caption(s,x,y,col='#adbcd0',align='left'){label(s,x,y,14,col,align,600,true)}
function xy(x,y,r,a){return [x+r*cos(a),y+r*sin(a)]}
function emblem(x,y,r,n,angle,col){poly(Array.from({length:n},(_,i)=>xy(x,y,r,i*TAU/n+angle)),col)}
function star(x,y,r,col){poly(Array.from({length:8},(_,i)=>xy(x,y,i%2?r*.23:r,i*PI/4)),col)}
const particles=Array.from({length:205},()=>[rand()*1440,rand()*810,rand()*1.35+.33,rand()*6])
const phase=rand()*6
let t=0,level=0,points=0,hits=0,misses=0,gap=null,last=null,worst=0,error='',down=false,held=null,trail=[],dist=null,ended=false,scoreEffects=[],start=performance.now()+3500,prev=start
const duration=16
let mouse=[-1,-1]
function hitValue(){return [100+round(level*50),500,160,100,200][index]}
function mark(hit,x,y,info=''){
 const p=hit?hitValue():-hitValue()
 points+=p
 if(hit)hits++;else misses++
 if(info)error=info
 scoreEffects.push({x,y,p,at:t})
}
function backdrop(){
 ctx.setTransform(1,0,0,1,0,0);ctx.fillStyle=sky;ctx.fillRect(0,0,c.width,c.height)
 ctx.setTransform(scale,0,0,scale,ox,oy)
 const g=ctx.createLinearGradient(0,0,0,810);g.addColorStop(0,sky);g.addColorStop(1,sea)
 box(0,0,1440,810,0,g);ctx.lineJoin=ctx.lineCap='round'
 for(const [x,y,r,a] of particles){
    ctx.globalAlpha=.32+.22*sin(t*1.6+a)
    if(index===1)ring(x+sin(t+a)*7,810-(y+t*r*12)%810,r*2,'#abffff')
    else if(index!==2)dot(x,y,r,'#e5f5ff')
 }
 ctx.globalAlpha=1
}
function hud(left){
 box(0,0,1440,115,0,'#080e1bcb');box(0,734,1440,76,0,'#080e1be8')
 box(0,113,1440,2,0,'#ffffff26');box(0,113,1440*left/duration,2,0,accent)
 for(let k=0;k<3;k++)line([[43+k*10,51],[54+k*10,33]],accent,5)
 caption('VECTOR     0'+(index+1)+'  /  05     '+sub.toUpperCase(),96,37,accent)
 label(title,40,78,36,'#ffffff','left',750)
 label(rule,720,770,19,'#f7fafc','center')
 const value=hitValue(),scoreColor=points<0?'#ffa6a6':accent
 const stats=[['SCORE',points,879,scoreColor],['HITS  +'+value,hits,1047,'#c4f8b5'],['MISSES  −'+value,misses,1177,'#ffa6a6'],['LEFT',left.toFixed(1)+'s',1307,'#a4b5cc']]
 for(const [s,v,x,col] of stats){caption(s,x,36,col);label(v,x,75,33,s==='SCORE'?scoreColor:'#ffffff','left',700,true)}
 caption('GAP  '+(gap===null?'—':gap+' ms'),40,758);caption('MAX  '+(worst||'—')+' ms',40,783)
 caption('LEVEL  0'+(1+floor(level*4)),1398,758,accent,'right');caption(error||'READY',1398,783,'#d6e3f5','right')
 for(const s of scoreEffects){const dt=t-s.at;if(dt>.65)continue;ctx.globalAlpha=1-dt/.65;label(s.p>0?'+'+s.p:'−'+abs(s.p),max(42,min(1398,s.x)),max(184,min(713,s.y-26))-dt*70,24,s.p>0?'#e3ffd0':'#ffa6a6','center',800)}
 ctx.globalAlpha=1
 if(performance.now()<start){box(505,134,430,40,20,'#070e1bd9');caption('ROUND STARTS IN  '+Math.ceil((start-performance.now())/1000),720,154,accent,'center')}
}
function finish(reason){
 ended=true;down=false;held=null;box(0,0,1440,810,0,'#030818bc')
 box(406,174,628,440,36,'#0e192bea')
 caption('VECTOR    /    '+title.toUpperCase(),720,234,accent,'center')
 label(reason,720,286,32,'white','center',650)
 label(points,720,385,114,points<0?'#ffa6a6':accent,'center',700,true)
 caption('POINTS',720,455,'#cbe1f0','center')
 line([[466,494],[974,494]],'#ffffff28')
 caption(hits+' HITS      '+misses+' MISSES      '+(worst||'—')+' ms MAX GAP',720,538,'white','center')
 caption(error||'NO CONTACT',720,576,accent,'center')
 again.hidden=false
}
again.onclick=e=>{if(e.isTrusted)location.reload()}
const comet=Array.from({length:5},(_,i)=>({offset:rand()*TAU,color:['#ffba42','#ffe48d','#fa7853','#ffd061','#ffb870'][i]}))
function pos(i,s){const a=comet[i].offset,q=s*(.52+i*.067)+s*s*.013+a;return [720+580*sin(q),193+106*i+36*sin(q*2.5+a)]}
function orbit(){
 glow(1140,177,520,'#e0657844');glow(220,448,460,'#903ee154')
 ctx.save();ctx.translate(1120,560);ctx.rotate(-.46);ctx.scale(1,.28);ring(0,0,305,'#ffbbd640',18);ring(0,0,335,'#ffbbd660',2);ctx.restore()
 const g=ctx.createLinearGradient(990,430,1220,705);g.addColorStop(0,'#ad6186');g.addColorStop(.33,'#64336a');g.addColorStop(1,'#301a4a');dot(1120,560,168,g)
 for(let i=0;i<3;i++)poly([[0,735],...Array.from({length:26},(_,j)=>[j*58,646+i*29-74*Math.pow(sin(j*4+i),6)]),[1440,735]],['#432459','#2e1d47','#1d1634'][i])
 comet.forEach(({color},i)=>{
  const [x,y]=pos(i,t),r=22-level*10
  for(let j=20;j>0;j--){const p=pos(i,t-j*.012);ctx.globalAlpha=(21-j)/85;dot(...p,r*(21-j)/23,color)}
  ctx.globalAlpha=1;glow(x,y,74,color+'94');ring(x,y,r+7,color+'ac',1.4);dot(x,y,r,color);star(x,y,r*.85,'#fff6d9');dot(x-4,y-5,3,'#fff')
 })
}
function shoot(x,y){
 let best=Infinity,id=0
 comet.forEach((o,i)=>{let p=pos(i,t),d=hypot(x-p[0],y-p[1]);if(d<best){best=d;id=i}})
 const hit=best<=22-level*10
 mark(hit,x,y,round(best*scale)+' px FROM CORE')
 if(hit)comet[id].offset+=1.7+rand()*2
}
let bead=[180,420],velocity=[0,0],direction=1
function wave(x){return 420+(102+level*25)*sin((x-180)*TAU/540)+25*sin((x-180)*TAU/270)}
function reef(dt){
 for(let j=0;j<4;j++){
  const pts=Array.from({length:75},(_,i)=>[i*20,588+50*j+42*sin(i*.27+j*6.7)+19*cos(i*.47+j*3)])
  poly([[0,810],...pts,[1440,810]],['#0b5662','#084651','#093343','#082733'][j])
 }
 for(let j=0;j<30;j++){let x=j*52;line(Array.from({length:15},(_,i)=>[x+10*sin(i*.43+t*1.5+j),740-i*(5+2*cos(j))]),j%2?'#137078':'#0a555f',4)}
 const path=Array.from({length:271},(_,i)=>[180+i*4,wave(180+i*4)])
 const width=75-34*level
 line(path,'#081b32',width+9);line(path,'#46ced2',width+3);line(path,'#0c5168',width)
 ctx.setLineDash([5,17]);ctx.lineDashOffset=-t*70*direction;line(path,'#83efe180',2.5);ctx.setLineDash([])
 const goal=direction>0?1260:180
 ring(goal,420,42+4*sin(t*3),accent,2);emblem(goal,420,29,6,t*.3,accent+'66');star(goal,420,21,accent)
 if(down&&held){
  const d=min(.04,dt)
  for(let i=0;i<2;i++){velocity[i]=(velocity[i]+(mouse[i]-bead[i])*d*430)*Math.exp(-24*d);bead[i]+=velocity[i]*d}
  const drift=abs(bead[1]-wave(bead[0]))
  error=round(drift*scale)+' px DRIFT'
  if(drift>width*.5||bead[0]<145||bead[0]>1295||hypot(mouse[0]-bead[0],mouse[1]-bead[1])>120){dropBead()}
  else if(hypot(bead[0]-goal,bead[1]-420)<23){mark(true,goal,420);held=null;direction*=-1;bead=[goal,420];velocity=[0,0]}
  else line([bead,mouse],'#ffefa2',2)
 }
 const [x,y]=bead;glow(x,y,75,'#ffe3acea');ring(x,y,31,'#ffe7bd',2);dot(x,y,23,'#e7a255');dot(x,y-3,20,'#fff3c2');dot(x-6,y-9,6,'#fff')
 label('PEARL',x,y-57,16,'#ffe7bd','center',700);caption('GATE',goal,491,accent,'center')
}
function dropBead(){mark(false,...bead);held=null;bead=[direction>0?180:1260,420];velocity=[0,0]}
const colors=['#ffa34a','#52d4ff','#c5f67b','#ff799d'],places=[254,565,875,1186]
const loads=Array.from({length:5},(_,i)=>({x:140+i*283,k:floor(rand()*4),y:555}))
function crate(o){
 const {x,y,k}=o,color=colors[k]
 box(x-54,y-42,112,103,13,'#06132174')
 box(x-52,y-50,104,104,10,'#111d2b');box(x-50,y-54,100,98,9,color)
 box(x-43,y-46,86,83,5,'#0e2230c5')
 for(const i of [-1,1])for(const j of [-1,1])dot(x+i*36,y-5+j*34,2.5,color)
 emblem(x,y-5,25,3+k,-PI/2,color)
}
function port(dt){
 for(let i=-8;i<22;i++)line([[i*100,115],[i*100-360,735]],'#ffffff0a',2)
 for(let j=0;j<20;j++)line([[0,120+34*j],[1440,120+34*j]],'#ffffff09')
 for(let i=0;i<4;i++){
   let x=places[i],col=colors[i]
   box(x-110,187,220,182,24,'#122237');box(x-96,202,192,146,18,'#203850')
   glow(x,275,110,col+'40');ctx.setLineDash([8,7]);ring(x,275,62,col,2.5);ctx.setLineDash([])
   emblem(x,275,32,i+3,-PI/2,col);caption('BAY 0'+(1+i),x,394,col,'center')
 }
 box(0,457,1440,198,0,'#111a2a');box(0,465,1440,178,0,'#384859')
 for(let i=-1;i<20;i++){
  const x=i*84+(t*132)%84
  box(x,477,80,155,7,'#243140');line([[x+8,481],[x+8,627]],'#ffffff13',2)
  poly([[x,459],[x+45,459],[x+55,467],[x+10,467]],'#ffca58')
 }
 for(const o of loads){
   if(o===held){o.x=mouse[0];o.y=mouse[1];continue}
   o.x+=dt*(108+level*152)
   if(o.x>1500){mark(false,1340,534,'LOST CARGO');recycle(o)}
   crate(o)
 }
 if(held)crate(held)
}
function recycle(o){o.x=min(-65,...loads.filter(a=>a!==o&&a!==held).map(a=>a.x-222));o.y=555;o.k=floor(rand()*4)}
const fleet=[]
let next=0,life=4
function city(dt){
 const x=720,y=427
 glow(720,427,450,'#ff5c464a')
 for(let i=0;i<24;i++)line([xy(x,y,180,i*TAU/24),xy(x,y,690,i*TAU/24)],'#fcccd016')
 for(let k=1;k<=5;k++)ring(x,y,k*104,'#ffac961e',1.5)
 for(let j=0;j<4;j++){
  const a=PI*.5*j
  arc(x,y,105,a+.1,a+1.47,j<life?'#95e7fa':'#634959',5)
 }
 dot(x,y,87,'#15182c')
 for(let i=-4;i<=4;i++){
   const h=42+32*cos(i*5)+25
   box(x+i*15-6,478-h,13,h,1,'#3e5978')
   for(let u=0;u<floor(h/11)-1;u++)box(x+i*15-4,485-h+u*11,7,4,0,(i+u)%3?'#f1da98':'#9ed4f7')
 }
 star(x,y-75,11,'#fffccd')
 if(t>=next){let a=rand()*TAU;fleet.push({a,d:min(625,285/abs(sin(a))),ally:rand()<.24,s:72+level*79+rand()*30});next=t+.76-level*.45}
 for(let i=fleet.length-1;i>=0;i--){
   const f=fleet[i]
   f.d-=dt*f.s;f.a+=dt*.13*sin(t*1.7+f.d*.01)
   const [u,v]=xy(x,y,f.d,f.a);f.x=u;f.y=v
   if(f.d<94){fleet.splice(i,1);if(!f.ally){life--;mark(false,u,v,'SHIELD HIT')}continue}
   const col=f.ally?'#5bd6ff':'#ff6549'
   glow(u,v,53,col+'82');line([[u,v],xy(u,v,66,f.a)],col+'55',4)
   ctx.save();ctx.translate(u,v);ctx.rotate(f.a)
   poly([[-24,0],[15,-18],[9,0],[15,18]],col)
   poly([[-12,0],[5,-6],[1,0],[5,6]],'#fff4ca')
   if(f.ally)ring(0,0,28,col,1.7)
   ctx.restore()
 }
 caption('SHIELD    '+max(0,life)+' / 4',720,565,'#bdeeff','center')
}
let cycle=-1,hitStart=false,period=1.68,beatStart=0,goalA=.27,goalB=.69,accounted=false
function pulse(dt){
 const x=720,y=426,r=230
 if(cycle<0||t-beatStart>=period){
    if(cycle>=0&&!accounted)mark(false,x,y,'MISSED WINDOW')
    if(cycle>=0)beatStart+=period
    cycle++;period=1.68-level*.68;goalA=.18+rand()*.15;goalB=.60+rand()*.15;hitStart=false;accounted=false
 }
 const f=(t-beatStart)/period
 for(let side of [-1,1])for(let j=0;j<20;j++){
  const h=15+(1+sin(5*t+j*.6))*60+(sin(j+phase)+1)*20
  box(720+side*(346+j*18)-4,y-h/2,8,h,4,(side<0?'#bbf57f':'#ff78b8')+(j%3?'55':'99'))
 }
 glow(x,y,320,(hitStart?'#ff6fa1':'#31ab87')+'4c')
 dot(x,y,r+32,'#101726');ring(x,y,r+41,'#80b7cc36',2)
 const angle=f=>f*TAU-PI/2
 for(let k=0;k<120;k++)line([xy(x,y,r-38,angle(k/120)),xy(x,y,r-32+(k%5?0:8),angle(k/120))],'#92bbcb80',1.5)
 ring(x,y,r,'#32465b',24)
 for(const [v,col] of [[goalA,'#a6fa59'],[goalB,'#ff67a9']]){arc(x,y,r,angle(v-.069/period),angle(v+.069/period),col,24)}
 line([xy(x,y,r-57,angle(f)),xy(x,y,r+26,angle(f))],'white',5)
 dot(...xy(x,y,r,angle(f)),7,'white');glow(...xy(x,y,r,angle(f)),34,'#ffffffcc')
 const col=hitStart?'#ff67a9':'#b9fa72'
 dot(x,y,down?137:145,'#213449');ring(x,y,down?137:145,col,2.6)
 label(accounted?'RESET':hitStart?'RELEASE':'HOLD',x,y-13,42,col,'center',800)
 caption('138 ms WINDOW',x,y+36,'#d8e4ef','center')
}
function touch(x,y,press){
 if(ended||performance.now()<start||t>=duration)return
 const now=performance.now()
 t=(now-start)/1000;level=min(.999,t/duration)
 if(last!==null){gap=round(now-last);worst=max(worst,gap)}
 last=now
 if(mode==='orbit'&&press)shoot(x,y)
 if(mode==='current'){
   if(press){if(hypot(x-bead[0],y-bead[1])<29)held=true;else mark(false,x,y,'MISSED GRIP')}
   else if(held)dropBead()
 }
 if(mode==='port'){
   if(press){held=loads.find(o=>abs(o.x-x)<51&&abs(o.y-y)<52);if(!held)mark(false,x,y,'MISSED CRATE')}
   else if(held){let d=hypot(x-places[held.k],y-275);mark(d<48-20*level,x,y,round(d*scale)+' px TO BAY');recycle(held);held=null}
 }
 if(mode==='citadel'&&press){
   const closest=fleet.slice().sort((a,b)=>hypot(x-a.x,y-a.y)-hypot(x-b.x,y-b.y))[0]
   const d=closest?hypot(x-closest.x,y-closest.y):Infinity
   if(d<24){fleet.splice(fleet.indexOf(closest),1);if(closest.ally)life--;mark(!closest.ally,x,y,closest.ally?'ALLY HIT':round(d*scale)+' px TO CORE')}
   else mark(false,x,y,Number.isFinite(d)?round(d*scale)+' px TO CORE':'EMPTY')
 }
 if(mode==='pulse'&&!accounted&&(press||hitStart)){
   const e=round((t-beatStart-period*(press?goalA:goalB))*1000)
   error=(e>0?'+':'')+e+' ms'
   const ok=abs(e)<=69&&hypot(x-720,y-426)<=145
   if(press&&ok)hitStart=true
   else {mark(!press&&hitStart&&ok,720,375,error);accounted=true}
 }
}
function point(e){mouse=[(e.clientX*devicePixelRatio-ox)/scale,(e.clientY*devicePixelRatio-oy)/scale]}
c.onpointermove=e=>{if(e.isTrusted)point(e)}
c.onpointerdown=e=>{if(!e.isTrusted||e.button!==0||down||ended)return;point(e);c.setPointerCapture(e.pointerId);down=true;touch(...mouse,true)}
c.onpointerup=e=>{if(!e.isTrusted||e.button!==0||!down)return;point(e);down=false;touch(...mouse,false)}
c.onpointercancel=()=>{down=false;if(mode==='current'&&held)dropBead();held=null}
document.addEventListener('visibilitychange',()=>{if(document.hidden&&!ended)finish('Round interrupted')})
function paint(){
 if(ended)return
 const now=performance.now(),dt=max(0,now-prev)/1000
 prev=max(start,now);t=max(0,(now-start)/1000);level=min(.999,t/duration)
 backdrop()
 ctx.save();ctx.beginPath();ctx.rect(0,115,1440,619);ctx.clip()
 ;[orbit,reef,port,city,pulse][index](dt)
 ctx.restore();hud(max(0,duration-t))
 if(t>=duration||life<=0)finish(life<=0?'City lost':'Time up')
 else requestAnimationFrame(paint)
}
paint()
})()
