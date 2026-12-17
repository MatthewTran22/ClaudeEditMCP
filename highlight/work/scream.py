# falls away: pitch sinks, gets duller and quieter, small echo
import sys;sys.path.insert(0,'.')
from engine import *
r=subprocess.run(["ffmpeg","-v","error","-i","work/dl_scream/w.wav","-f","f32le","-"],capture_output=True).stdout
x=np.frombuffer(r,np.float32).astype(float); a=np.abs(x); on=np.nonzero(a>.05*a.max())[0]; x=x[max(on[0]-200,0):on[-1]+2000]; print(len(x)/SR)
n=int(len(x)*1.22); sp=np.linspace(1.04,.62,n); pos=np.cumsum(sp); pos=pos[pos<len(x)-1]; y=np.interp(pos,np.arange(len(x)),x); u=np.linspace(0,1,len(y))
y=y*(1-u)+band(y,200,1400)*u; y*=10**(-20*u**1.3/20)
o=np.zeros(len(y)+int(.6*SR)); o[:len(y)]+=y
for d,g in((.13,.25),(.27,.14),(.42,.08)): k=int(d*SR); o[k:k+len(y)]+=band(y,250,1500)*g
o[:100]*=np.linspace(0,1,100); o/=np.abs(o).max()*1.2; s=np.stack([o,o],1); i=(s*32767).astype('<i2')
with wave.open('sounds/scream_fall.wav','wb') as w: w.setnchannels(2);w.setsampwidth(2);w.setframerate(SR);w.writeframes(i.tobytes())
print(len(o)/SR)
