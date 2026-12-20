# speech-band level as one digit per 50 ms, with the words of each second
import json,sys,os,subprocess,numpy as np
SRC=os.environ.get("EDITOR_TEST_VIDEO") or os.path.join(os.path.expanduser("~"),"Downloads","videoplayback.mp4")
W=json.load(open("../../editor/library/videoplayback-497469321/project.json",encoding='utf8'))['words']
def run(a,b):
    r=subprocess.run(["ffmpeg","-v","error","-ss",str(a),"-t",str(b-a),"-i",SRC,"-af","highpass=f=250,lowpass=f=4000","-ac","1","-ar","16000","-f","f32le","-"],capture_output=True).stdout
    x=np.frombuffer(r,np.float32);n=800
    x=x[:len(x)//n*n].reshape(-1,n);d=20*np.log10(np.sqrt((x**2).mean(1))+1e-6)
    s=np.clip((d+50)/4,0,9).astype(int)
    print(f"== {a}-{b}")
    for i in range(0,len(s),20):
        t=a+i/20
        print(f"{t:.2f} {''.join(map(str,s[i:i+20]))} "+' '.join(f"{w['text']}@{w['start']%100:.2f}" for w in W if t<=w['start']<t+1))
for q in sys.argv[1:]:
    a,b=map(float,q.split(','));run(a,b)
