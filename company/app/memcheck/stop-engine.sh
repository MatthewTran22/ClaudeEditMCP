#!/bin/sh
# Stops the engine of a test: each program under it by process id first (children before parents), then
# the engine itself, then lists what is left of them. Never stops anything it did not start.
cd "$(dirname "$0")"
node -e "
const c=require('./cdp');const {execSync}=require('child_process');
const p=c.procs().filter(x=>x.role==='engine'||x.role.startsWith('child:'));
const kids=p.filter(x=>x.role!=='engine').reverse(), eng=p.find(x=>x.role==='engine');
for(const k of kids){try{execSync('taskkill /PID '+k.pid+' /F',{stdio:'ignore'});console.log('stopped',k.pid,k.role)}catch(e){console.log('gone',k.pid)}}
if(eng){try{execSync('taskkill /PID '+eng.pid+' /F',{stdio:'ignore'});console.log('stopped engine',eng.pid)}catch(e){console.log('engine gone')}}
"
sleep 2
node -e "const c=require('./cdp');console.log('left of mine:',JSON.stringify(c.procs().filter(x=>x.role==='engine'||x.role.startsWith('child:')).map(x=>[x.pid,x.role])))"
