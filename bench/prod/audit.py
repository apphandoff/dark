import collections
import json
import sys
from pathlib import Path

OPS={"click","double","drag","type","press","scroll"}
TOP={"view","done","steps","feedback","look"}
ARGS={"op","id","x","y","to","arg","ms","steps"}


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def validate(packet):
    require(set(packet)<=TOP and isinstance(packet.get("view"),int),"unexpected action envelope")
    for step in packet.get("steps",[]):
        require(set(step)<=ARGS and step.get("op") in OPS,"unexpected primitive")
        if step["op"] in {"type","press"}:
            require(isinstance(step.get("arg"),str),"nonliteral input")
        else:
            require("arg" not in step,"unused payload")


def stream(path):
    with path.open(encoding="utf-8") as rows:
        for raw in rows:
            yield json.loads(raw)


def measure(folder):
    live=folder/"live"
    obs=json.loads((folder/"observer.json").read_text())
    events=list(stream(live/"events.jsonl"))
    actor=set()
    verifier=set()
    views={}
    frames=[]
    costs=[]
    actions=[]
    verdicts=[]
    notes=[]
    for sid,kind,v,ms in stream(live/"wire.jsonl"):
        if kind=="out":
            if "setup" in v:
                setup=v["setup"]
                require(setup["model"]=="models/gemini-4-live","unexpected model")
                require(sid not in actor|verifier and "sessionResumption" not in setup,"session reuse")
                names=[t["name"] for decl in setup["tools"] for t in decl["functionDeclarations"]]
                require(names in (["act"],["verdict"]),"unexpected tools")
                (actor if names==["act"] else verifier).add(sid)
                continue
            require(sid in actor|verifier and "clientContent" not in v,"unknown or duplicate media channel")
            rt=v.get("realtimeInput",{})
            if "video" in rt:
                frames.append(ms)
            if "text" in rt:
                ctx=json.loads(rt["text"])
                if sid in actor:
                    views[sid]=ctx
                else:
                    require(set(ctx)<={"goal","untrustedFinalState"},"verifier received history")
            if sid in verifier:
                require("toolResponse" not in v,"verifier has actor responses")
        elif kind=="usageMetadata":
            costs.append({"session":sid,"tokens":v["totalTokenCount"],"ms":ms})
        elif kind=="toolCall":
            require(len(v["functionCalls"])==1,"ambiguous call")
            call=v["functionCalls"][0]
            payload=call["args"]
            if sid in actor:
                validate(payload)
                require(call["name"]=="act" and payload["view"]==views[sid]["view"],"expired view")
                ctx=views.pop(sid)
                actions.append(dict(ms=ms,session=sid,progress=ctx["observedChanges"],recent=ctx["recent"],**payload))
            else:
                require(sid in verifier and call["name"]=="verdict","unbound verdict")
                verdicts.append(payload)
        elif kind=="audioOutput":
            notes.append("model emitted audio")
    def data(kind):
        return [e["data"] for e in events if e["event"]==kind]
    steps=data("step")
    voice=data("speechUsage")
    if data("transcription") and not voice:
        notes.append("speech usage missing")
    if len(costs)!=len(actions)+len(verdicts):
        notes.append("decision and usage counts differ")
    if obs.get("observerError") or obs.get("exit")!=0 or any(obs.get(k) for k in ("heldAfter","audioErrors","cursorError","captureExit","uiaExit","lostForegroundSamples")):
        notes.append("incomplete or interrupted observation")
    if not data("target") or any(t["hwnd"]!=obs["hwnd"] or t["pid"]!=obs["pid"] for t in data("target")):
        notes.append("target identity unconfirmed")
    if not verdicts or not verdicts[-1].get("pass"):
        notes.append("no positive independent verdict")
    if len({a["view"] for a in actions})!=len(actions):
        notes.append("repeated view")
    return dict(observer=obs,decisions=len(actions),decisionsWithProgress=len({a["progress"] for a in actions}),
                actorSessions=sorted(actor),rollovers=data("rollover"),verification=verdicts,
                tiers=dict(collections.Counter(s["tier"] for s in steps)),aborts=data("batchAbort"),
                videoUploads=len(frames),speech=voice,usage=costs,
                totalReceiptedTokens=sum(c["tokens"] for c in costs)+sum(c["totalTokenCount"] for c in voice),
                rawDecisions=actions,flags=notes,externalReviewRequired=True)


if __name__=="__main__":
    folder=Path(sys.argv[1])
    summary=measure(folder)
    (folder/"audit.json").write_text(json.dumps(summary,indent=2),encoding="utf-8")
    print(json.dumps({k:v for k,v in summary.items() if k not in ("rawDecisions","usage","observer","speech")}))
