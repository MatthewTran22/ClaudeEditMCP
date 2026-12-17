import json,sys,subprocess,numpy as np
p=json.load(open(sys.argv[1],encoding='utf8'))
def find(o,path=''):
    if isinstance(o,dict):
        for k,v in o.items():
            if isinstance(v,list) and len(v)>3000: print(path+k,len(v),str(v[:2])[:200]); 
            find(v,path+k+'.') if isinstance(v,dict) else None
print(list(p.keys())); find(p)
