#!/usr/bin/env python3
"""GPU clock, GPU busy time and CPU clocks of the phone, without root.

Record for 18 s while a program runs, then read the file here:
   adb shell 'cat > /data/misc/perfetto-configs/gpu.cfg' < tools/bcn-test/gpu_clock.cfg
   adb shell perfetto --txt -c /data/misc/perfetto-configs/gpu.cfg -o /data/misc/perfetto-traces/gpu.trace
   adb exec-out cat /data/misc/perfetto-traces/gpu.trace > gpu.trace
   tools/bcn-test/gpu_clock.py gpu.trace
Reads the few fields of the trace itself (protobuf; ftrace events 11 cpu_frequency,
332 gpu_frequency, 488 gpu_work_period), so nothing has to be installed.
"""
import sys,collections
def fields(b):
    i=0;n=len(b)
    while i<n:
        k=s=0
        while True:
            c=b[i];i+=1;k|=(c&127)<<s;s+=7
            if c<128:break
        f,w=k>>3,k&7
        if w==0:
            v=s=0
            while True:
                c=b[i];i+=1;v|=(c&127)<<s;s+=7
                if c<128:break
        elif w==2:
            l=s=0
            while True:
                c=b[i];i+=1;l|=(c&127)<<s;s+=7
                if c<128:break
            v=b[i:i+l];i+=l
        elif w==1: v=b[i:i+8];i+=8
        elif w==5: v=b[i:i+4];i+=4
        else: raise ValueError(w)
        yield f,v
d=open(sys.argv[1],'rb').read(); ev=collections.defaultdict(list)
for f,p in fields(d):
    if f!=1: continue
    for g,q in fields(p):
        if g!=1 or not isinstance(q,bytes): continue
        for h,e in fields(q):
            if h!=2: continue
            t=None
            for k,v in fields(e):
                if k==1: t=v
                elif isinstance(v,bytes) and k>2:
                    try: ev[k].append((t,dict(fields(v))))
                    except Exception: pass
if len(sys.argv)>2 and sys.argv[2]=='raw':
    for k,l in sorted(ev.items()): print(k,len(l),l[0],l[-1])
    sys.exit()
def steps(l,key):
    r=collections.defaultdict(list)
    for t,v in sorted(l,key=lambda x:x[0]): r[v.get(key,0)].append((t,v))
    return r
alls=[t for l in ev.values() for t,_ in l]; t0,t1=min(alls),max(alls)
out=[]
fr=sorted((t,v.get(2,0)) for t,v in ev[332])
if fr:
    s=0; hist=collections.Counter()
    for (a,x),(b,_) in zip(fr,fr[1:]+[(t1,0)]): s+=x*(b-a); hist[x//1000]+=b-a
    tot=sum(hist.values()); out.append("GPU clock mean %.0f MHz (%s)"%(s/tot/1000,' '.join("%d:%.0f%%"%(k,100*v/tot) for k,v in sorted(hist.items(),reverse=True) if v/tot>.04)))
w=collections.Counter()
for t,v in ev[488]: w[v.get(2)]+=v.get(5,0)
out.append("GPU busy "+' '.join("uid %s %.1f%%"%(u,100*x/(t1-t0)) for u,x in w.most_common(2)))
for c,l in sorted(steps(ev[11],2).items()):
    if c in(0,4,7):
        s=0
        for (a,x),(b,_) in zip(l,l[1:]+[(t1,{})]): s+=x.get(1,0)*(b-a)
        out.append("cpu%d %.0f"%(c,s/max(1,t1-l[0][0])/1000))
print('; '.join(out))
