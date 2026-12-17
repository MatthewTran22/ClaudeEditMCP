import json,sys
W=json.load(open("../editor/library/videoplayback-497469321/project.json",encoding='utf8'))['words']
for q in sys.argv[1:]:
    a,b=map(float,q.split(','));print('==',q,' '.join(f"{w['text']}@{w['start']:.2f}" for w in W if a<=w['start']<b))
