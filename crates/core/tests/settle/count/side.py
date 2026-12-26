from score import *
D,st=read('r_side.txt')
print('stills',len(st))
for b in ('plain','line','half','disc','board'):
    q=[(s[4],)+tuple(map(float,s[5:8]))+(s[8],)+tuple(map(float,s[9:13])) for s in st if s[1]==b]
    acc=[x for x in q if x[0]!='drew']
    for lab,z in (('accepted',acc),('accepted & settled',[x for x in acc if x[4]=='false'])):
        w=[x for x in z if x[5]>x[2]+1e-9]; far=[x for x in z if (x[5]-x[2])/x[1]>.1]
        if z: print(b,lab,len(z),f'worse {len(w)} = {100*len(w)/len(z):.1f}%',f'>0.1r {len(far)}',f'worst +{max((x[5]-x[2])/x[1] for x in z):.3f}r',f'median {np.median([x[2] for x in z]):.3f} -> {np.median([x[5] for x in z]):.3f} px','good->bad',sum(x[2]<=.5*x[1]<x[5] for x in z))
for size in ('larger','small'):
    for a in('today','rim'):
        q=[v for k,v in D.items() if k[0]==a and k[1].endswith(size)]
        print('passing',size,a,len(q),'silent wrong',sum(map(silent,q)))
g=[(k,s) for k,d in D.items() if k[0]=='rim' for s in d['settle'] if float(s[2])<=.5*float(s[1])<float(s[5])]
print('passing good->bad',len(g),g[:4])
