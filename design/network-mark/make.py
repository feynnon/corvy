import re,pathlib,html
S=pathlib.Path(__file__).parent
I=pathlib.Path('simple-icons/icons')  # the npm package simple-icons, unpacked here
path=lambda n: re.search(r' d="([^"]+)"',(I/f'{n}.svg').read_text()).group(1)
LOGO={'wa':path('whatsapp'),'sg':path('signal'),'fb':path('messenger'),'ig':path('instagram')}
NET={'wa':('WhatsApp','#1fae55'),'sg':('Signal','#3b45fd'),'sl':('Slack','#5b2a5e'),'fb':('Messenger','#0866ff'),'ig':('Instagram','#d6246e')}
def glyph(n,size,color):
    if n=='sl':
        return f'<svg aria-hidden="true" width="{size}" height="{size}" viewBox="0 0 24 24" fill="none" stroke="{color}" stroke-width="3" stroke-linecap="round" style="flex-shrink: 0; display: block"><path d="M9.5 3.5 7 20.5M17 3.5l-2.500 17M4 9h16.500M3.500 15H20"></path></svg>'
    return f'<svg aria-hidden="true" width="{size}" height="{size}" viewBox="0 0 24 24" fill="{color}" style="flex-shrink: 0; display: block"><path d="{LOGO[n]}"></path></svg>'
def badge(n,size,inner,ring=None):
    r=f'; box-shadow: 0 0 0 2px {ring}' if ring else ''
    return f'<span style="width: {size}px; height: {size}px; border-radius: 50%; background: {NET[n][1]}; display: flex; align-items: center; justify-content: center; flex-shrink: 0{r}">{glyph(n,inner,"#ffffff")}</span>'
KIND={'image':'M3 4.800h2l1-1.600h4l1 1.600h2a1.200 1.200 0 0 1 1.200 1.200v5.600a1.200 1.200 0 0 1-1.200 1.200H3a1.200 1.200 0 0 1-1.200-1.200V6A1.200 1.200 0 0 1 3 4.800zM8 6.200a2.400 2.400 0 1 0 0 4.800 2.400 2.400 0 0 0 0-4.800z',
'audio':'M8 1.800a2 2 0 0 1 2 2v4a2 2 0 0 1-4 0v-4a2 2 0 0 1 2-2zM3.800 7.600a4.200 4.200 0 0 0 8.400 0M8 11.800v2.400',
'location':'M8 14.200s4.400-4.200 4.400-7.800a4.400 4.400 0 0 0-8.800 0c0 3.600 4.400 7.800 4.400 7.800zM8 4.800a1.600 1.600 0 1 0 0 3.200 1.600 1.600 0 0 0 0-3.200z'}
def kind(k): return f'<svg aria-hidden="true" width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="#55554f" stroke-width="1.3" stroke-linejoin="round" stroke-linecap="round" style="flex-shrink: 0"><path d="{KIND[k]}"></path></svg>' if k else ''
def pic(p,size):
    kind_,a,b=p
    if kind_=='initials': inner=f'<span style="color: #ffffff; font-weight: 600; font-size: {13 if size>=36 else 11}px">{b}</span>'
    elif kind_=='person': inner=f'<svg aria-hidden="true" width="{size}" height="{size}" viewBox="0 0 40 40" style="display: block"><circle cx="20" cy="42" r="14" fill="{b[1]}"></circle><circle cx="20" cy="17" r="7.5" fill="{b[0]}"></circle><path d="M12 16c0-6 3.500-9 8-9s8 3 8 9c-2-3-4-4.500-8-4.500S14 13 12 16z" fill="{b[2]}"></path></svg>'
    elif kind_=='house': inner=f'<svg aria-hidden="true" width="{size}" height="{size}" viewBox="0 0 40 40" style="display: block"><rect y="26" width="40" height="14" fill="#6f9a63"></rect><path d="M9 20 20 11l11 9v12H9z" fill="#f3ead9"></path><path d="M7 21 20 10l13 11" fill="none" stroke="#a5492f" stroke-width="3"></path><rect x="17" y="23" width="6" height="9" fill="#a5492f"></rect></svg>'
    elif kind_=='hills': inner=f'<svg aria-hidden="true" width="{size}" height="{size}" viewBox="0 0 40 40" style="display: block"><circle cx="28" cy="12" r="4" fill="#fff3c9"></circle><path d="M0 34 13 15l9 12 5-7 13 16v4H0z" fill="#4c6157"></path><path d="M13 15l4 5.500-4-1-3.500 1z" fill="#ffffff"></path></svg>'
    return f'<div aria-hidden="true" style="width: {size}px; height: {size}px; border-radius: 50%; overflow: hidden; background: {a}; display: flex; align-items: center; justify-content: center; flex-shrink: 0">{inner}</div>'
P={'fam':('house','#bcd7e6',''),'jonas':('initials','#3d5a80','JW'),'lea':('person','#d9c3e6',('#e8b896','#6b4fa0','#4a2f22')),'climb':('hills','#a9c6d6',''),
'paula':('person','#cfe3d2',('#f0c8a4','#2f6f4f','#b8863b')),'som':('initials','#7a3b52','PS'),'team':('initials','#3b6b75','PT'),'ben':('person','#f0d9b8',('#c98f68','#8a5a1c','#241c18')),
'neigh':('initials','#6b4fa0','N'),'mara':('person','#e6cfc3',('#8d5a3c','#a5492f','#1c1512'))}
ROWS=[('fam','Family &amp; friends','wa','16:39','Paula: ','image','Photo',True,''),
('jonas','Jonas Weber','wa','15:20','','','Perfect, I’ll send an invite for Thursday',False,'Work'),
('lea','Lea Krause','sg','14:02','You: ','','see you there',False,''),
('paula','Paula Weber','wa','13:47','','audio','I’ll bring the cake, you bring the',True,''),
('climb','Climbing group','sg','12:10','Tobi: ','','who’s in on Thursday?',False,''),
('som','Practice Dr. Sommer','wa','11:31','','','Your appointment is confirmed.',False,''),
('team','Product team','sl','10:05','Mara: ','','agenda for Monday is up',False,'Work'),
('ben','Ben Weber','wa','Sun','You: ','','on my way',False,''),
('neigh','Neighbours','wa','Sun','Sam: ','location','Location',False,''),
('mara','Mara Lindt','wa','Sat','','','Thanks for the intro!',False,'')]
def board(v,title):
    def face(key,net,size,bg):
        p=pic(P[key],size)
        if v=='A':
            b=18 if size>=36 else 14
            return f'<div style="position: relative; flex-shrink: 0">{p}<span title="{NET[net][0]}" style="position: absolute; right: -4px; bottom: -3px">{badge(net,b,round(b*.62),bg)}</span></div>'
        if v=='D':
            return f'<div title="{NET[net][0]}" style="flex-shrink: 0; border-radius: 50%; padding: 2px; margin: -4px; border: 2px solid {NET[net][1]}">{p}</div>'
        return p
    def row(i,r):
        key,name,net,time,frm,k,text,unread,tag=r
        bg='#eef2fb' if i==0 else '#ffffff'
        chip=lambda t: f'<span style="flex-shrink: 0; padding: 0 6px; border-radius: 5px; background: #e6e6e1; color: #4a4a45; font-size: 11px; line-height: 18px">{t}</span>'
        tags=(chip(tag) if tag else '')
        w=600 if unread else 400
        end=''
        if v=='B': end=f'<span title="{NET[net][0]}" style="margin-left: auto; padding-left: 8px">{glyph(net,14,"#8b8b84")}</span>'
        if v=='C' and net!='wa': end=f'<span style="margin-left: auto; padding-left: 8px; color: #55554f; font-size: 12px; flex-shrink: 0">{NET[net][0]}</span>'
        return f'''        <a href="#" style="display: flex; gap: 12px; padding: 12px 16px; text-decoration: none; color: #1c1c1e; background: {bg}">
          {face(key,net,40,bg)}
          <div style="flex: 1; min-width: 0">
            <div style="display: flex; align-items: center; gap: 8px"><span style="font-weight: {w}; white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{name}</span>{tags}<span style="margin-left: auto; color: #55554f; font-size: 12px; flex-shrink: 0">{time}</span></div>
            <div style="display: flex; align-items: center; gap: 4px; margin-top: 3px; color: #4a4a45"><span style="flex-shrink: 0">{frm.strip()}</span>{kind(k)}<span style="white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{text}</span>{end}</div>
          </div>
        </a>'''.replace('<span style="flex-shrink: 0"></span>','')
    def netrow(n,count):
        name=NET[n][0]
        mark={'A':badge(n,18,11),'B':glyph(n,15,'#6b6b65'),'C':'','D':f'<span style="width: 12px; height: 12px; box-sizing: border-box; border-radius: 50%; border: 2.5px solid {NET[n][1]}; flex-shrink: 0"></span>'}[v]
        return f'    <a href="#" style="display: flex; align-items: center; justify-content: space-between; padding: 8px 10px; border-radius: 8px; color: #1c1c1e; text-decoration: none"><span style="display: flex; align-items: center; gap: 10px">{mark}{name}</span><span style="color: #55554f">{count}</span></a>'
    view=lambda t,c,on=False: f'    <a href="#" style="display: flex; align-items: center; justify-content: space-between; padding: 8px 10px; border-radius: 8px; color: #1c1c1e; text-decoration: none{"; background: #e6e6e1; font-weight: 600" if on else ""}"><span>{t}</span>{c}</a>'
    num=lambda n: f'<span style="color: #55554f; font-weight: 400">{n}</span>'
    seg=lambda items: '<div style="display: flex; padding: 2px; gap: 2px; border-radius: 8px; background: #e6e6e1">'+''.join(f'<button type="button" style="flex: 1; border: 0; padding: 5px 10px; border-radius: 6px; font-size: 12px; '+('background: #ffffff; color: #1c1c1e; font-weight: 600; box-shadow: 0 1px 2px rgba(0,0,0,.15)' if on else 'background: transparent; color: #4a4a45')+f'">{t}</button>' for t,on in items)+'</div>'
    def msg(who,key,text,time,first=True,me=False):
        if me: return f'<div style="align-self: flex-end; max-width: 70%; background: #2457c5; color: #ffffff; padding: 8px 12px; border-radius: 14px; line-height: 1.5">{text}<div style="font-size: 11px; margin-top: 2px">{time}</div></div>'
        side=pic(P[key],30) if first else '<div style="width: 30px; flex-shrink: 0"></div>'
        name=f'<div style="font-size: 12px; font-weight: 600; color: #55554f; margin-bottom: 2px">{who}</div>' if first else ''
        return f'<div style="display: flex; gap: 8px; align-items: flex-start; max-width: 70%">{side}<div style="background: #ffffff; border: 1px solid #e3e3df; padding: 8px 12px; border-radius: 14px; line-height: 1.5">{name}{text}<div style="font-size: 11px; color: #55554f; margin-top: 2px">{time}</div></div></div>'
    sub='WhatsApp · 5 people'
    if v=='B': sub=f'<span style="display: flex; align-items: center; gap: 5px">{glyph("wa",12,"#6b6b65")}WhatsApp · 5 people</span>'
    body=f'''<div style="width: 100%; min-height: 800px; display: flex; background: #ffffff; font-size: 13px; line-height: 1.4; color: #1c1c1e; font-family: -apple-system, BlinkMacSystemFont, Inter, system-ui, sans-serif">
  <nav aria-label="Views" style="width: 232px; flex-shrink: 0; background: #f4f4f2; border-right: 1px solid #e3e3df; padding: 20px 12px; box-sizing: border-box; display: flex; flex-direction: column; gap: 2px">
    <div style="font-weight: 700; font-size: 15px; padding: 4px 10px 16px">Inbox</div>
    <div style="padding: 0 10px 14px">{seg([('All',True),('Work',False),('Private',False)])}</div>
{view('All chats',num(292),True)}
{view('Needs reply','')}
{view('Unread','<span style="background: #c2410c; color: #ffffff; border-radius: 10px; padding: 0 7px; font-weight: 600">2</span>')}
{view('Official mail','')}
    <div style="font-size: 11px; font-weight: 600; color: #55554f; letter-spacing: 0.06em; text-transform: uppercase; padding: 20px 10px 6px">Networks</div>
{netrow('wa',271)}
{netrow('sg',21)}
{netrow('sl','connect')}
{netrow('fb','connect')}
{netrow('ig','connect')}
    <div style="margin-top: auto; padding: 12px 10px; border-top: 1px solid #e3e3df; color: #55554f; font-size: 12px">All on this Mac · synced 16:40</div>
  </nav>
  <section aria-label="Chats" style="width: 360px; flex-shrink: 0; border-right: 1px solid #e3e3df; display: flex; flex-direction: column">
    <div style="padding: 16px">
      <label for="q-{v}" style="position: absolute; left: -9999px">Search all chats</label>
      <input id="q-{v}" placeholder="Search all chats" style="width: 100%; box-sizing: border-box; padding: 9px 12px; border: 1px solid #e3e3df; border-radius: 8px; font: inherit; background: #fbfbf9">
    </div>
    <div style="display: flex; flex-direction: column">
{chr(10).join(row(i,r) for i,r in enumerate(ROWS))}
    </div>
  </section>
  <main style="flex: 1; min-width: 0; display: flex; flex-direction: column">
    <header style="display: flex; align-items: center; justify-content: space-between; padding: 14px 24px; border-bottom: 1px solid #e3e3df; gap: 16px; flex-wrap: wrap">
      <div style="display: flex; align-items: center; gap: {'16' if v in 'AD' else '12'}px">{face('fam','wa',40,'#ffffff')}
        <div><h1 style="margin: 0; font-weight: 600; font-size: 15px">Family &amp; friends</h1><div style="color: #55554f; font-size: 12px; margin-top: 2px">{sub}</div></div>
      </div>
      <div style="display: flex; gap: 16px; align-items: center">{seg([('Work',False),('Private',True)])}<label style="display: flex; align-items: center; gap: 8px; color: #4a4a45; font-size: 12px"><input type="checkbox" checked style="accent-color: #2457c5">Agents may read</label></div>
    </header>
    <div style="flex: 1; padding: 24px; display: flex; flex-direction: column; gap: 6px; background: #fbfbf9">
      <div style="align-self: center; color: #55554f; font-size: 12px; margin: 12px 0 4px">Monday 28 December</div>
      {msg('Paula Weber','paula','Who is coming on Sunday?','16:19')}
      {msg('Paula Weber','paula','1 pm at ours','16:20',first=False)}
      {msg('Ben Weber','ben','Us! What can we bring?','16:29')}
      {msg('','','Me too, I’ll make a salad','16:34',me=True)}
      {msg('Paula Weber','paula','Perfect. The table is already set.','16:39')}
    </div>
    <form style="display: flex; gap: 10px; padding: 14px 24px; border-top: 1px solid #e3e3df">
      <label for="reply-{v}" style="position: absolute; left: -9999px">Reply</label>
      <input id="reply-{v}" placeholder="Reply on WhatsApp" style="flex: 1; min-width: 0; padding: 10px 12px; border: 1px solid #e3e3df; border-radius: 8px; font: inherit">
      <button type="button" style="padding: 10px 18px; border: 0; border-radius: 8px; background: #2457c5; color: #ffffff; font: inherit; font-weight: 600">Send</button>
    </form>
  </main>
</div>'''
    return body, f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>{title}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700&amp;display=swap">
<style>
body{{margin:0}}
a{{color:#2457c5}}a:hover{{color:#173d8f}}
</style>
</helmet>
{body}
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{{"$preview":{{"width":1280,"height":800}}}}'>
class Component extends DCLogic {{
renderVals() {{
return {{}};
}}
}}
</script>
</body>
</html>
'''
for v,f,t in [('A','NetworkA','Logo on the picture'),('B','NetworkB','Grey logo at the edge'),('C','NetworkC','Only the exception is named'),('D','NetworkD','Ring around the picture')]:
    b,full=board(v,t)
    (S/'project'/f'{f}.dc.html').write_text(full)
    (S/f'{v}.html').write_text('<!doctype html><meta charset="utf-8"><style>body{margin:0}</style>'+b)
