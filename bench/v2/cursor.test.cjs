const assert=require('node:assert/strict')
const {measurement}=require('./cursor.cjs')
const rows='ms,x,y,foreground\n0,20,20,1\n1909,23,24,1\n3310,23,24,0\n'
const loss=measurement(rows,0,'Observer lost foreground')
assert.equal(loss.eligible,false)
assert.equal(loss.error,'Observer lost foreground')
assert.equal(loss.maxDelta,5)
assert.equal(loss.durationMs,3310)
assert.equal(loss.foreground,false)
assert.equal(measurement(rows,0).eligible,false)
assert.equal(measurement('',0).eligible,false)
assert.equal(measurement('ms,x,y,foreground\n0,0,0,1\n10,0,0,1',0).eligible,undefined)
const {verifyWatch}=require('./watch.cjs')
const addresses={SendInput:'7fff00001000',SetCursorPos:'7fff00002000',SetPhysicalCursorPos:'7fff00002000',mouse_event:'7fff00003000'}
const trace='ModLoad: 00007fff00000000 00007fff10000000   C:\\WINDOWS\\System32\\user32.dll\n 0 e 00007fff00001000\n 1 e 00007fff00002000\n 2 e 00007fff00003000\nLast event: abc.12: Exit process 0:abc, code 0\n'
assert.equal(verifyWatch(trace,addresses),0)
assert.throws(()=>verifyWatch(trace.replace(' 1 e',' 1 d'),addresses))
assert.throws(()=>verifyWatch(trace.replace('Exit process','Breakpoint 1 hit'),addresses))
assert.throws(()=>verifyWatch(trace.replace('code 0','code 1'),addresses))
