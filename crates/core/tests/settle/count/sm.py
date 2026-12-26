import held
from held import *
held.D,_=read('r_falls.txt'); D=held.D
P=get('sm','sm0.fit','sm3.fit')
import an
B={(x['kind'],x['seed']):x for x in an.load('sm','sm3.fit') if x['which']=='fall'}
H=set(range(680,700))|set(range(1200,1350))
A=[]
for (k,s),x in B.items():
    if 'g' not in x['r'] or x['r']['sigma']>1e30: continue
    d=D[('today',k,s)]; A.append((s in H,x['radius'],wrong(d),silent(d),abs(x['r']['g']-x['gain'])>1.96*x['r']['sigma']))
def say(l,q): print(l,sum(a[4] for a in q),'/',len(q),f'{100*np.mean([a[4] for a in q]):.1f}%','| outside: wrong place',sum(a[4] and a[2] for a in q),'right',sum(a[4] and not a[2] for a in q),'| wrong place in',sum(a[2] for a in q),'unmarked',sum(a[3] for a in q),'| outside & unmarked',sum(a[4] and a[3] for a in q))
say('4.5-8',A); say(' held',[a for a in A if a[0]]); say(' calibration',[a for a in A if not a[0]])
for lo,hi in((4.5,5.5),(5.5,6.5),(6.5,8)): say(f' {lo}-{hi}',[a for a in A if lo<=a[1]<hi])
