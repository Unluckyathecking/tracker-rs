import held,score
from held import *
held.D,_=read('r_sizes2.txt'); D=held.D
P=get('st','st0.fit','st3.fit'); print(len(P))
for lo in('8','9.5','11','12.5','14','16'):
    q=[x for x in P if x['kind'].startswith(f'step {lo},')]
    allq=[d for k,d in D.items() if k[1].startswith(f'step {lo},')]
    row(lo+' all',q); row('   places right',[x for x in q if x['ok']]); row('   a place wrong',[x for x in q if not x['ok']])
    o=[x for x in q if x['e']>x['w1']]
    print('    outside after:',len(o),'of which a place wrong',sum(not x['ok'] for x in o),'| clips with a wrong place',sum(map(wrong,allq)),'/',len(allq),'unmarked',sum(map(silent,allq)))
L=[('4.5-8 (8 kinds)',False)]
held.D,_=read('r_falls.txt'); held.D={**held.D}
