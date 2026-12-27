import cv2,json,sys
from pathlib import Path
import numpy as np

folder=Path(sys.argv[1])
span=json.loads((folder/'idle.json').read_text())
frames=0
for line in (folder/'live/wire.jsonl').read_text(encoding='utf8').splitlines():
    session,direction,value,at=json.loads(line)
    if direction=='out' and span['start']<=at<span['end'] and 'video' in value.get('realtimeInput',{}):
        frames+=1
prev=None
changes=[]
for i,at in enumerate(span['samples']):
    image=cv2.imread(str(folder/f'idle-{i}.png'),0)
    if prev is not None:
        y,x=np.nonzero(cv2.absdiff(image,prev)>24)
        if len(x)>8 and np.ptp(x)<=4 and np.ptp(y)>=8:
            changes.append([int(x.min()),int(y.min()),int(y.max()),at])
    prev=image
print(json.dumps(dict(blinks=len(changes),idleFrames=frames,idleMs=span['end']-span['start'],caretChanges=changes)))
