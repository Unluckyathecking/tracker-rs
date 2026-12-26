from score import *
D,_=read(sys.argv[1] if len(sys.argv)>1 else 'r_falls.txt')
E8=['all, small','all, small, 30','all, 30','blur, 30','all','blur','small and blur','small and blur, 30']
arms=sorted({k[0] for k in D}); print({a:sum(k[0]==a for k in D) for a in arms})
def sel(arm,f): return [v for k,v in D.items() if k[0]==arm and f(k[1])]
L=lambda n:n in E8 and 'small' not in n; Sm=lambda n:n in E8 and 'small' in n; N=lambda n:n.startswith('near')
for a in arms:
    print('==',a)
    for lab,f in (('larger',L),('small',Sm),('near',N)):
        q=sel(a,f)
        if not q: continue
        c=[d for d in q if 'fall' in d['curve']]
        print(lab,'clips',len(q),'| curve',cov([d['curve']['fall'] for d in c]),'| silent wrong',sum(map(silent,q)))
        for nm,g in (('nosilent',lambda d:not silent(d)),('nosilent-fall',lambda d:not silent(d,'fall')),('nowrong',lambda d:not wrong(d))):
            print('    ',nm,cov([d['curve']['fall'] for d in c if g(d)]))
    for lab,f in (('30/s',lambda n:L(n) and n.endswith('30')),('60/s',lambda n:L(n) and not n.endswith('30'))):
        c=[d['curve']['fall'] for d in sel(a,f) if 'fall' in d['curve']]
        w=[d['curve']['fall'] for d in sel(a,f) if 'fall' in d['curve'] and not wrong(d)]
        print(' larger',lab,cov(c),'| nowrong',cov(w))
b=[k for k in D if k[0]=='rim' and Sm(k[1])]
print('small identical',sum(D[k].get('raw')==D[('today',)+k[1:]].get('raw') and D[k]['curve']==D[('today',)+k[1:]]['curve'] for k in b if ('today',)+k[1:] in D),'of',len(b))
g=[];
for k,d in D.items():
    if k[0]!='rim': continue
    for s in d['settle']:
        r,o,_,ref,o2=float(s[1]),float(s[2]),s[3],s[4],float(s[5])
        if o<=.5*r and o2>.5*r: g.append((k,s))
print('good->bad',len(g),g[:5],'of',sum(len(d['settle']) for k,d in D.items() if k[0]=='rim'))
