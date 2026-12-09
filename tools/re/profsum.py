import json,sys,collections
p=json.load(open(sys.argv[1]))
nodes={n['id']:n for n in p['nodes']}
parent={}
for n in p['nodes']:
    for c in n.get('children',[]): parent[c]=n['id']
dt=collections.Counter(); 
for s,d in zip(p['samples'],p['timeDeltas']): dt[s]+=d
self_=collections.Counter(); total=collections.Counter()
def name(n):
    cf=n['callFrame']; return f"{cf['functionName'] or '(anon)'} {cf['url'].split('/')[-1]}:{cf['lineNumber']+1}"
for nid,t in dt.items():
    self_[name(nodes[nid])]+=t
    seen=set(); x=nid
    while x in nodes:
        nm=name(nodes[x])
        if nm not in seen: total[nm]+=t; seen.add(nm)
        x=parent.get(x)
    
print('SELF'); [print(f"{t/1000:8.0f}ms {n}") for n,t in self_.most_common(15)]
print('TOTAL'); [print(f"{t/1000:8.0f}ms {n}") for n,t in total.most_common(25)]
