import math
def hole(x,y,s,skx=0,sky=0,o=1,sx=1):
    h=s/2
    return f'<rect x="{-h}" y="{-h}" width="{s}" height="{s}" rx="7" opacity="{o}" transform="matrix({sx} {sky} {skx} 1 {x} {y})"/>'
DEFS='''<defs>
<linearGradient id="a" gradientUnits="userSpaceOnUse" x1="400" y1="430" x2="960" y2="760"><stop offset="0" stop-color="#8a2bfc"/><stop offset=".22" stop-color="#7a3cfb"/><stop offset=".45" stop-color="#4d5cee"/><stop offset=".65" stop-color="#1f7fdc"/><stop offset=".85" stop-color="#0aa0c8"/><stop offset="1" stop-color="#00cdbb"/></linearGradient>
<linearGradient id="r" gradientUnits="userSpaceOnUse" x1="130" y1="0" x2="1121" y2="0"><stop offset="0" stop-color="#a02cfd"/><stop offset=".34" stop-color="#8b2bfb"/><stop offset=".55" stop-color="#4a5bf5"/><stop offset=".74" stop-color="#1b9be6"/><stop offset=".9" stop-color="#08dfd6"/><stop offset="1" stop-color="#05ffd9"/></linearGradient>
<linearGradient id="b" gradientUnits="userSpaceOnUse" x1="800" y1="0" x2="1121" y2="0"><stop offset="0" stop-color="#075a78"/><stop offset=".55" stop-color="#0a8f97"/><stop offset="1" stop-color="#12e3c4"/></linearGradient>
<linearGradient id="t" gradientUnits="userSpaceOnUse" x1="130" y1="0" x2="455" y2="0"><stop offset="0" stop-color="#7d2ae0"/><stop offset="1" stop-color="#4a1d9c"/></linearGradient>
<linearGradient id="e" gradientUnits="userSpaceOnUse" x1="108" y1="0" x2="1121" y2="0"><stop offset="0" stop-color="#e8a8ff"/><stop offset=".45" stop-color="#b9a4ff"/><stop offset=".75" stop-color="#6fd6ff"/><stop offset="1" stop-color="#5cffe9"/></linearGradient>
<linearGradient id="d" gradientUnits="userSpaceOnUse" x1="0" y1="700" x2="0" y2="960"><stop offset="0" stop-color="#160634" stop-opacity=".15"/><stop offset="1" stop-color="#160634" stop-opacity=".62"/></linearGradient>
<linearGradient id="s" gradientUnits="userSpaceOnUse" x1="915" y1="735" x2="960" y2="880"><stop offset="0" stop-color="#03283f" stop-opacity=".55"/><stop offset="1" stop-color="#03283f" stop-opacity="0"/></linearGradient>
</defs>'''
A='M648 66 1155 1024H964L648 404 385 921H182Z'
FRONT='M108 1020C108 880 165 765 297 713 440 655 600 655 765 630 960 602 1108 560 1121 470V600C1108 690 1000 738 835 765 700 787 570 795 440 825 290 862 175 930 135 1010 128 1026 112 1034 108 1020Z'
TOP='M108 1020C108 880 165 765 297 713 440 655 600 655 765 630 960 602 1108 560 1121 470'
BACK='M790 354C930 340 1110 385 1121 470 1121 500 1100 525 1070 545 1010 502 940 490 860 488Z'
TAIL='M108 1012C108 1036 126 1049 160 1050L370 1049Q384 1049 390 1037L455 908C380 920 290 912 215 900 170 940 148 975 135 1010Z'
def logo(small=False):
    s=f'<path d="{BACK}" fill="url(#b)"/>'
    if not small: s+='<g fill="#041d30">'+hole(876,417,48,0,.04)+hole(970,430,48,0,.14)+hole(1055,456,44,0,.35,1,.82)+'</g>'
    s+=f'<path d="{A}" fill="url(#a)"/><path d="M426 840 385 921H182L300 700H498Z" fill="url(#d)"/><path d="M835 760 1000 715 1100 920 910 920Z" fill="url(#s)"/>'
    s+=f'<path d="{TAIL}" fill="url(#t)"/>'
    if not small: s+='<g fill="#170a3c">'+hole(166,986,40,0,0,1,.7)+hole(243,990,47)+hole(332,990,47)+hole(406,981,40,-.35,0,.6,.7)+'</g>'
    s+=f'<path d="{FRONT}" fill="url(#r)"/>'
    if not small:
        s+='<g fill="#0a1636">'+hole(671,705,55,0,-.07,.45)+hole(774,692,53,0,-.1,.85)+hole(875,674,51,0,-.14)+hole(971,645,47,0,-.25)+hole(1057,601,42,0,-.5)+'</g>'
        s+=f'<path d="{TOP}" fill="none" stroke="url(#e)" stroke-width="7" stroke-linecap="round"/>'
    return s
def svg(body,vb,extra=''): return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb}">{DEFS}{extra}{body}</svg>\n'
open('logo.svg','w').write(svg(logo(),'90 50 1085 1016'))
BG='<radialGradient id="g1" cx=".3" cy=".35" r=".7"><stop offset="0" stop-color="#2d0a66"/><stop offset="1" stop-color="#0a0816" stop-opacity="0"/></radialGradient><radialGradient id="g2" cx=".8" cy=".55" r=".6"><stop offset="0" stop-color="#023848"/><stop offset="1" stop-color="#0a0816" stop-opacity="0"/></radialGradient>'
def icon(m,r,k,small):
    # 1024 canvas, margin m, corner r; logo box is 1047 wide (108..1155), 984 tall (66..1050)
    w=1024-2*m; sc=w*k/1047; tx=512-sc*631.5; ty=512-sc*558
    box=lambda f:f'<rect x="{m}" y="{m}" width="{w}" height="{w}" rx="{r}" fill="{f}"/>'
    return svg(box('#0b0a18')+box('url(#g1)')+box('url(#g2)')+f'<g transform="translate({tx:.1f} {ty:.1f}) scale({sc:.4f})">{logo(small)}</g>','0 0 1024 1024',f'<defs>{BG}</defs>')
open('icon.svg','w').write(icon(0,200,.76,False)); open('icon-small.svg','w').write(icon(0,180,.86,True)); open('icon-mac.svg','w').write(icon(100,185,.76,False)); open('icon-mac-small.svg','w').write(icon(60,185,.84,True))
open('test.svg','w').write(svg('<rect width="1260" height="1110" fill="#0a0816"/>'+logo(),'0 0 1260 1110'))
