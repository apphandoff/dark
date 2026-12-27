import sys
import json
from rapidocr_onnxruntime import RapidOCR
from pathlib import Path

import cv2
import numpy as np

def inspect(folder):
    src = cv2.imread(str(folder / 'after.png'))
    height, width = src.shape[:2]
    gray = cv2.cvtColor(src, cv2.COLOR_BGR2GRAY)
    if np.median(gray) < 128:
        gray = 255 - gray
    ink = (gray < 145).astype(np.uint8) * 255
    closed = cv2.morphologyEx(ink, cv2.MORPH_CLOSE, np.ones((5, 5), np.uint8))
    n, inside, stats, _ = cv2.connectedComponentsWithStats(255 - closed)
    areas = {}
    for i in range(1, n):
        x, y, w, h, pixels = map(int, stats[i])
        if min(x, y, width-x-w, height-y-h) <= 0 or w < 36 or h < 23:
            continue
        if pixels < .48*w*h or pixels > .38*width*height:
            continue
        areas[i] = [x,y,w,h]
    reader=RapidOCR(intra_op_num_threads=2, inter_op_num_threads=1)
    texts, confidence = {}, {}
    for i,(x,y,w,h) in areas.items():
        candidates=[]
        for pad in sorted({4, min(9,h//5), min(13,h//4)}):
            region=src[y+pad:y+h-pad,x+pad:x+w-pad]
            result,_=reader(region,use_det=False,use_cls=False)
            if result:
                candidates.append((result[0][1],result[0][0].strip()))
        score,word=max(candidates,default=(0,''))
        confidence[i]=score
        texts[i]=word if score>=.85 else ''
    labels = json.loads((folder / 'task.json').read_text())['names']
    nodes = {name:[areas[i] for i in areas if texts[i]==name] for name in labels}
    exact = len(nodes)==3 and all(len(matches)==1 for matches in nodes.values())
    links = []
    overlay = src.copy()
    if exact:
        lines = ink.copy()
        for name in labels:
            x,y,w,h = nodes[name][0]
            cv2.rectangle(lines,(x-6,y-6),(x+w+6,y+h+6),0,-1)
            cv2.rectangle(overlay,(x,y),(x+w,y+h),(0,180,0),2)
        n, image, dimensions, _ = cv2.connectedComponentsWithStats(cv2.morphologyEx(lines,cv2.MORPH_CLOSE,np.ones((4,4),np.uint8)))
        for i in range(1,n):
            if max(dimensions[i,2:4]) < 14:continue
            yy,xx = np.where(image==i)
            tied=[]
            for name in labels:
                x,y,w,h=nodes[name][0]
                dist=np.hypot(np.maximum(0,np.maximum(x-xx,xx-x-w)),np.maximum(0,np.maximum(y-yy,yy-y-h)))
                if dist.min() <= 18:
                    tied.append(name)
            if len(tied)==2:
                links.append(tied)
                overlay[yy,xx]=(34,68,252)
    cv2.imwrite(str(folder / 'graded.png'),overlay)
    correct = exact and all(pair in links for pair in [labels[:2],labels[1:]])
    report = dict(areas=areas,confidence=confidence,texts=texts,nodes=nodes,connectors=links,correct=correct)
    (folder / 'visual.json').write_text(json.dumps(report, indent=2))
    return correct

if __name__=='__main__':
    sys.exit(0 if inspect(Path(sys.argv[1]).resolve()) else 1)
