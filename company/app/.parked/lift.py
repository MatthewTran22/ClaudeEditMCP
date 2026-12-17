import re,sys
L=open(sys.argv[1],encoding='utf8').read().split('\n')
def part(a,b): return '\n'.join(l for l in L[a-1:b])
src='/* Lifted from design/mock/index.html, the approved look. Change values only when DESIGN.md does. */\n'
w=lambda p,t: open(p,'w',encoding='utf8',newline='\n').write(src+t+'\n')
w('ui/kit/base.css', part(12,121))
w('ui/panels/panels.css', part(122,278)+'\n'+part(279,331)+'\n'+part(448,492))
w('ui/timeline/timeline.css', part(332,447))
t=part(534,560)
pairs=re.findall(r"(\w+): '((?:<path[^']*)+)'", t)
pairs=[(n,p) for n,p in pairs]
out='''//! Our own icons, lifted from the approved mock: 16 px grid, 1.3 px line, square ends. Do not mix in an
//! icon library: the weights will not match.

use leptos::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
'''
cam=lambda n: {'del':'Delete','vol':'Volume','warn':'Warning','trimL':'RemoveLeft','trimR':'RemoveRight','prev':'PreviousJoin','next':'NextJoin','full':'FullWindow','eye':'Show','back':'BringBack'}.get(n, n[0].upper()+n[1:])
for n,_ in pairs: out+=f'    {cam(n)},\n'
out+='}\n\nimpl Icon {\n    fn drawing(self) -> &\'static str {\n        match self {\n'
for n,p in pairs: out+=f'            Icon::{cam(n)} => r#"{p}"#,\n'
out+='''        }
    }
}

/// `<Picture icon=Icon::Undo/>`
#[component]
pub fn Picture(#[prop(into)] icon: Signal<Icon>) -> impl IntoView {
    view! { <svg class="i" viewBox="0 0 16 16" aria-hidden="true" inner_html=move || icon.get().drawing()></svg> }
}
'''
open('ui/kit/src/icons.rs','w',encoding='utf8',newline='\n').write(out)
print(len(pairs),[cam(n) for n,_ in pairs])
