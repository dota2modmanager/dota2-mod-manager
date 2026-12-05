# Parse the VRF dump of a .vcs: combos, variables, per-combo bindings, bytecode frames.
import re, json, sys
t=open(sys.argv[1]).read()
def section(name, nxt):
    a=t.find('\t'+name+' ='); b=t.find('\t'+nxt+' =', a+1); return t[a:b]
def blocks(s): return s.split('\n\t\t{')[1:]
g=lambda blk,k: (re.search(r'\b'+k+r' = (.*)',blk) or [None,''])[1].strip().strip('"')
combos=[(g(b,'m_szName'),int(g(b,'m_nMin')),int(g(b,'m_nMax')),int(g(b,'m_nComboIndexValue'))) for b in blocks(section('m_staticComboArray','m_staticComboRuleArray'))]
dyn=[(g(b,'m_szName'),int(g(b,'m_nMin')),int(g(b,'m_nMax')),int(g(b,'m_nComboIndexValue'))) for b in blocks(section('m_dynamicComboArray','m_dynamicComboRuleArray'))]
var=[dict(name=g(b,'m_szName'),rt=int(g(b,'m_registerType')),n=int(g(b,'m_nRegisterElements') or 0),src=g(b,'m_pSourceString')) for b in blocks(section('m_variableDescriptionArray','m_textureChannelProcessorArray'))]
ids=[int(x) for x in re.findall(r'-?\d+', section('m_staticComboIDs','m_byteCodeData').split('=',1)[1])]
data=[]
for b in section('m_staticComboData','m_staticComboIDs').split('\n\t\t{\n\t\t\tm_nConstantBufferSize')[1:]:
    allv=re.search(r'm_allVars = \s*\{\s*m_indexAndRegisterOffsetArray = \s*\[([^\]]*)\]',b)
    arr=[int(x) for x in re.findall(r'-?\d+', allv.group(1))] if allv else []
    data.append(dict(cb=int(b.split('\n',1)[0].strip(' =')), allvars=arr, bcidx=int(g(b,'m_nByteCodeDataIdx')), dynids=[int(x) for x in re.findall(r'\d+', re.search(r'm_dynamicComboIDs = \s*\[([^\]]*)\]',b).group(1))], bci=[int(x) for x in re.findall(r'-?\d+', re.search(r'm_byteCodeIndex = \s*\[([^\]]*)\]',b).group(1))] ))
bc=[]
for b in section('m_byteCodeData','m_dynamicComboArray' if '\tm_dynamicComboArray' in t[t.find('m_byteCodeData'):] else 'm_zz').split('\n\t\t{\n\t\t\tm_nOffs')[1:]:
    bc.append(dict(offs=int(b.split('\n',1)[0].strip(' =')), size=int(g(b,'m_nSize')), inner=[int(x) for x in re.findall(r'\d+', re.search(r'm_offs = \s*\[([^\]]*)\]',b).group(1))]))
json.dump(dict(combos=combos,dyn=dyn,var=var,ids=ids,data=data,bc=bc),open(sys.argv[2],'w'))
print(len(combos),'static combos',len(dyn),'dyn',len(var),'vars',len(ids),'ids',len(data),'data',len(bc),'bytecode frames')
