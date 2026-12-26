from score import *
from an import load
D,_=read('r_falls.txt')
def get(folder,a,b):
    A,B=[{(x['kind'],x['seed'],x['which']):x for x in load(folder,f)} for f in(a,b)]
    o=[]
    for k in A:
        if k[2]!='fall' : continue
        x,y=A[k],B[k]
        if 'g' not in x['r'] or x['r']['sigma']>1e30: continue
        d=D[('today',k[0],k[1])]
        t=np.array(x['t']);y0=np.array(x['y']);
        v=np.abs(np.diff(y0)/np.diff(x['k'])) if len(y0)>1 else np.array([0])
        o.append(dict(kind=k[0],small=x['small'],slow=x['slow'],r=x['radius'],ok=not wrong(d),far=v.max()/x['radius'],e=abs(x['r']['g']-x['gain'])/x['gain'],w0=1.96*x['r']['sigma']/x['gain'],w1=1.96*y['r']['sigma']/x['gain']))
    return o
def row(lab,q):
    if not q: return
    e=np.array([x['e'] for x in q]); w0=np.array([x['w0'] for x in q]); w1=np.array([x['w1'] for x in q]); n=len(q)
    f=lambda w:f"{(e>w).sum()}/{n} = {100*(e>w).mean():.1f}%, ± {100*np.median(w):.2f}%, needs x{np.quantile(e/w,.95):.2f}"
    print(lab.ljust(26),'| before',f(w0).ljust(48),'| after',f(w1).ljust(48),f'| own ratio {np.median(w1/w0):.2f} | err {100*np.median(e):.2f}%')
if __name__=='__main__':
    P=get('h2','h2_0.fit','h2_3.fit'); N=get('h3','h3_0.fit','h3_3.fit')
    row('all 8 kinds',P); row('followed well',[x for x in P if x['ok']]); row('not followed well',[x for x in P if not x['ok']])
    for lab,s in (('larger 14-24',False),('small 4.5-8',True)):
        q=[x for x in P if x['small']==s]; row(lab,q); row('  well',[x for x in q if x['ok']]); row('  30/s',[x for x in q if x['slow']]); row('  60/s',[x for x in q if not x['slow']])
    row('near 12.6-15.4',N); row('  well',[x for x in N if x['ok']])
    A=P+N
    for a,b in((4.5,6),(6,8),(12.6,14),(14,16),(16,20),(20,24.1)): row(f'radius {a}-{b}',[x for x in A if a<=x['r']<b])
    for a,b in((0,1),(1,2),(2,4),(4,8),(8,99)): row(f'fastest {a}-{b} radii/pic',[x for x in A if a<=x['far']<b]); row('   well',[x for x in A if a<=x['far']<b and x['ok']])
    held=set(range(680,700))|set(range(1200,1350))
    for r in (True,False):
        for arm in('today','step'):
            v=[rel(d['curve']['fall']) for k,d in D.items() if k[0]==arm and k[2] in held and 'small' not in k[1] and not k[1].startswith('near') and k[1].endswith('30')==r and 'fall' in d['curve']]; print('30/s' if r else '60/s',arm,len(v),np.median(v))
