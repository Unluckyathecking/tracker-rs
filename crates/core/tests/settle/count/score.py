import sys,re,collections as C,numpy as np,ast
S='./'
def read(f):
    D=C.defaultdict(lambda:{'places':{},'check':{},'curve':{},'runs':[],'settle':[],'clicks':None}); st=[]
    for l in open(S+f):
        l=l.rstrip('\n')
        if l.startswith('STILL|') or l.startswith('today@STILL') : st.append(l.split('@')[-1].split('|')); continue
        if '@' not in l: continue
        arm,l=l.split('@',1); p=l.split('|'); 
        if p[0] not in('RUN','BACK','CHECK','CURVE','CLICKS','SETTLE'): continue
        d=D[arm,p[1],int(p[2])]
        if p[0]=='RUN':
            fr=int(p[3]); pl={fr:float(p[7])}
            for t in p[8].split():
                q=t.split(':')
                if len(q)==6: pl[int(q[0])]=float(q[1])
            d['runs'].append((fr,pl)); d['raw']=d.get('raw','')+l
        elif p[0]=='BACK': d['runs']=[r for r in d['runs'] if r[0]!=int(p[3])]
        elif p[0]=='CHECK': d['check'][p[3]]=ast.literal_eval(p[4])
        elif p[0]=='SETTLE': d['settle'].append((p[4],)+tuple(p[5:]))
        elif p[0]=='CLICKS': d['clicks']=1
        elif p[0]=='CURVE':
            m=re.findall(r'\((-?[\d.e+-]+|NaN), ([\d.e+-]+|NaN|inf)\)',p[5])
            if len(m)==3: d['curve'][p[3]]=(float(p[4]),float(m[2][0]),float(m[2][1]),p[5])
    # keep only finished clips
    return {k:v for k,v in D.items() if v['clicks']},st
def places(d): 
    o={}
    for _,p in d['runs']: o.update(p)
    return o
def silent(d,which='all'):
    c=set(d['check'].get(which,d['check'].get('all',[]))); return any(o>.5 and k not in c for k,o in places(d).items())
def wrong(d): return any(o>.5 for o in places(d).values())
def out(c): return abs(c[1]-c[0])>c[2]
def rel(c): return abs(c[1]/c[0]-1)*100
def cov(L): n=len(L); k=sum(map(out,L)); return f'{k}/{n} = {100*k/max(n,1):.2f}%  med± {np.median([100*c[2]/abs(c[0]) for c in L]) if n else 0:.3f}%  med err {np.median([rel(c) for c in L]) if n else 0:.4f}%'
