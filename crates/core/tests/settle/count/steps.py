from score import *
D,_=read('r_sizes.txt')
for lo in ('8','9.5','11','12.5'):
    q=[(k,d) for k,d in D.items() if k[1].startswith(f'step {lo},')]
    c=[d['curve']['fall'] for k,d in q if 'fall' in d['curve']]
    w=[d['curve']['fall'] for k,d in q if 'fall' in d['curve'] and not wrong(d)]
    print(lo,'clips',len(q),'silent',sum(silent(d) for _,d in q),'|',cov(c),'| well',cov(w))
