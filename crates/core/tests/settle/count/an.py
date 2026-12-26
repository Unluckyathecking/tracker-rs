import json,sys,os,collections,numpy as np
S=os.path.dirname(os.path.abspath(__file__))
def load(folder,fits):
    out=[]
    for l in open(fits):
        if not l.startswith('FIT|'): continue
        _,f,which,tc,r=l.rstrip('\n').split('|',4)
        r=json.loads(r); d=json.load(open(f'{folder}/{f}'))
        m=d['project']['objects'][0]['marks']
        ks=sorted(map(int,m)); t=np.array([m[str(k)]['time'] for k in ks])
        y=np.array([m[str(k)]['pixel']['y'] for k in ks]); tr=np.array([d['truths'][k][1] for k in ks])
        yy=np.array([m[str(k)]['cov']['yy'] for k in ks])**.5
        run=np.array([m[str(k)]['run'] if m[str(k)]['run'] is not None else -1 for k in ks])
        sm=np.array([d['smears'][k] for k in ks])
        s=np.ones(len(ks),bool) if which=='all' else t>=d['released']-1e-9
        if which=='fall':s=(t>=d['released'])
        kind,seed=d['head'].split('|')
        out.append(dict(kind=kind,seed=int(seed),which=which,tc=int(tc),r=r,gain=d['gain'],rate=d['rate'],radius=d['radius'],small='small' in kind,slow='30' in kind,
          k=np.array(ks)[s],t=t[s],y=y[s],e=(y-tr)[s],s=yy[s],run=run[s],smear=sm[s],n=int(s.sum()),clicks=d['clicks'],N=len(d['truths'])))
    return out
def cover(rs):
    rs=[x for x in rs if 'g' in x['r'] and x['r']['sigma']<1e30]
    if not rs: return '-'
    miss=[abs(x['r']['g']-x['gain'])>1.96*x['r']['sigma'] for x in rs]
    w=np.median([1.96*x['r']['sigma']/x['gain'] for x in rs])*100; er=np.median([abs(x['r']['g']/x['gain']-1) for x in rs])*100
    return f"{sum(miss)}/{len(rs)} = {100*np.mean(miss):.1f}%  med± {w:.2f}%  med err {er:.2f}%"
