/* ================= LanMate · 互动功能 =================
   找电脑 / 公共聊天室 / 投票与接龙 / 收取文件 / 剪贴板接力 / 远程锁屏关机。
   依赖页面全局（state、MACHINES、M、esc、showToast、showBanner…）和 bridge.js 挂在 window 上的 sendFileTo。
   设备之间的信令统一用「CTL|」开头的消息：有送达回执，但不进聊天记录。 */
(function(){
  if(window.__DEMO_MODE__)return;
  const T=window.__TAURI__;if(!T||!T.core||!T.event)return;
  const invoke=T.core.invoke,listen=T.event.listen;
  const byId=id=>document.getElementById(id);

  const style=document.createElement("style");
  style.textContent=`
/* ---- 互动功能（找电脑 / 聊天室 / 投票接龙） ---- */
.op-label{font-size:11px;color:var(--text-tertiary);margin:12px 0 6px}
#findMeLayer{position:fixed;inset:0;z-index:200;display:none;align-items:center;justify-content:center;background:rgba(30,28,26,.9);cursor:pointer}
#findMeLayer.show{display:flex}
.find-me-card{text-align:center;color:#fff;padding:24px;user-select:none}
.find-me-icon{font-size:72px;line-height:1.2}
.find-me-title{font-size:20px;opacity:.8;margin-top:8px}
.find-me-name{font-size:56px;font-weight:700;line-height:1.3;margin:6px 0}
.find-me-sub{font-size:22px;opacity:.85}
.find-me-hint{font-size:14px;opacity:.6;margin-top:28px}
.room-layout{flex:1;min-height:0;display:flex;gap:16px}
.room-main{flex:1;min-width:0;display:flex;flex-direction:column}
.room-side{width:340px;flex-shrink:0;display:flex;flex-direction:column;border:1px solid var(--border-default);border-radius:10px;background:var(--bg-panel)}
.room-side-head{padding:10px 14px;font-weight:600;font-size:13px;border-bottom:1px solid var(--border-default);flex-shrink:0}
.room-input{display:flex;gap:8px;align-items:flex-end;padding:10px 0 0;border-top:1px solid var(--border-default);margin-top:8px;flex-shrink:0}
.room-input textarea{flex:1;border:1px solid var(--border-default);border-radius:8px;padding:8px 10px;font-size:13px;font-family:var(--font);resize:none;outline:none;height:46px;line-height:20px}
.room-msg{display:flex;gap:10px;padding:6px 4px}
.room-body{min-width:0}
.room-meta{font-size:12px;color:var(--text-secondary)}
.room-meta .m-time{margin-left:8px;font-size:11px;color:var(--text-tertiary)}
.room-text{font-size:13px;line-height:20px;word-break:break-word;white-space:pre-wrap}
.poll-card{border:1px solid var(--border-default);border-radius:10px;padding:10px 12px;margin:8px;background:var(--bg-app)}
.poll-title{font-size:13px;font-weight:600;line-height:18px}
.poll-sub{font-size:11px;color:var(--text-tertiary);margin:2px 0 6px}
.poll-opt{position:relative;border:1px solid var(--border-default);border-radius:8px;padding:6px 8px;margin-top:6px;font-size:12px;cursor:pointer;background:var(--bg-panel);overflow:hidden}
.poll-opt:hover{border-color:var(--brand-500)}
.poll-opt.on{border-color:var(--brand-500);background:var(--brand-50)}
.poll-opt.locked{cursor:default}
.poll-opt.locked:hover{border-color:var(--border-default)}
.poll-opt .poll-t{position:relative}
.poll-opt .poll-n{position:relative;float:right;color:var(--text-tertiary);margin-left:8px}
.poll-bar{position:absolute;left:0;top:0;bottom:0;width:100%}
.poll-bar i{display:block;height:100%;background:var(--brand-100)}
.poll-foot{display:flex;gap:6px;align-items:center;margin-top:8px}
.poll-foot span{font-size:11px;color:var(--text-tertiary);margin-right:auto}
.clip-text{max-height:120px;overflow:auto;font-size:12px;white-space:pre-wrap;background:var(--bg-app);border-radius:8px;padding:8px 10px}
#qrBox svg{width:100%;height:100%;display:block}
`;
  document.head.appendChild(style);

  /* ---- 公共小工具 ---- */
  let me={id:"",name:"",device:"",ip:""};
  async function refreshMe(){
    try{
      const p=await invoke("get_self_info");
      if(p)me={id:p.id,name:p.user||"",device:p.device||"",ip:p.addr||"",httpPort:p.http_port||43112};
    }catch(e){}
  }
  refreshMe();
  setInterval(refreshMe,30000);   // 换网络 / 改昵称后，找电脑、投照片用到的地址和名字随之更新

  let beepCtx=null;
  function beep(freq){
    try{
      const AC=window.AudioContext||window.webkitAudioContext;if(!AC)return;
      if(!beepCtx)beepCtx=new AC();
      const hit=()=>{
        const t=beepCtx.currentTime,o=beepCtx.createOscillator(),g=beepCtx.createGain();
        o.type="sine";o.frequency.value=freq||880;
        g.gain.setValueAtTime(.0001,t);g.gain.exponentialRampToValueAtTime(.35,t+.02);g.gain.exponentialRampToValueAtTime(.0001,t+.25);
        o.connect(g);g.connect(beepCtx.destination);o.start(t);o.stop(t+.3);
      };
      if(beepCtx.state==="suspended")beepCtx.resume().then(hit).catch(()=>{});else hit();
    }catch(e){}
  }
  function loadJSON(key,fb){try{const v=JSON.parse(localStorage.getItem(key));return v==null?fb:v}catch(e){return fb}}
  function saveJSON(key,v){try{localStorage.setItem(key,JSON.stringify(v))}catch(e){}}
  function hhmm(ts){const d=new Date(ts);return String(d.getHours()).padStart(2,"0")+":"+String(d.getMinutes()).padStart(2,"0")}
  /* 发一条控制消息：成功只提示一句，失败说明原因 */
  function ctlSend(peerId,text,okMsg){
    return invoke("send_chat",{peerId,text:"CTL|"+text}).then(r=>{
      showToast(r.ok?okMsg:("没有送达："+(r.error||"对方已离线")));
      return r;
    }).catch(e=>{showToast("没有送达："+e);return{ok:false,error:String(e)}});
  }
  function ctlBroadcast(text){
    return Promise.all(MACHINES.filter(m=>m.online).map(m=>invoke("send_chat",{peerId:m.id,text:"CTL|"+text}).catch(()=>null)));
  }
  /* 通用小弹窗：沿用页面自带的弹窗样式，点遮罩或 ✕ 关闭 */
  function modal(title,bodyHTML,buttons){
    const host=document.querySelector(".window")||document.body;
    const mask=document.createElement("div");
    mask.className="modal-mask open";
    mask.style.zIndex=80;
    mask.innerHTML='<div class="modal" style="width:480px;height:auto;max-height:80%">'
      +'<div class="modal-head">'+esc(title)+'<button class="icon-btn" style="margin-left:auto" data-x="1"><svg class="ic ic-s"><use href="#ic-x"/></svg></button></div>'
      +'<div style="padding:16px 20px;display:flex;flex-direction:column;gap:10px">'+bodyHTML
      +'<div style="display:flex;justify-content:flex-end;gap:8px">'
      +buttons.map((b,i)=>'<button class="btn '+(b.primary?"btn-primary":"btn-secondary")+' btn-sm" data-i="'+i+'">'+esc(b.text)+'</button>').join("")
      +'</div></div></div>';
    mask.addEventListener("click",ev=>{
      if(ev.target===mask||ev.target.closest("[data-x]")){mask.remove();return}
      const b=ev.target.closest("[data-i]");
      if(b){const fn=buttons[+b.dataset.i].onClick;if(fn)fn(mask)}
    });
    host.appendChild(mask);
    return mask;
  }
  const INPUT='style="width:100%;border:1px solid var(--border-default);border-radius:8px;padding:8px 10px;font-size:13px;font-family:var(--font);outline:none"';

  /* ---- 找电脑：对方屏幕整屏显示机主与机器名并响铃 ---- */
  window.findMachine=function(id){
    const m=M(id);if(!m)return;
    if(!m.online){showToast(m.name+" 已离线，无法响铃");return}
    ctlSend(id,"RING","已让「"+m.name+"」响铃，它的屏幕会显示机主和机器名");
  };
  let ringAt=0;
  function ringShow(fromName){
    const now=Date.now();
    if(now-ringAt<10000)return;   // 同一阵子只响一次，免得被人连续按着玩
    ringAt=now;
    let el=byId("findMeLayer");
    if(!el){
      el=document.createElement("div");el.id="findMeLayer";document.body.appendChild(el);
      el.addEventListener("click",()=>el.classList.remove("show"));
    }
    el.innerHTML='<div class="find-me-card"><div class="find-me-icon">🔍</div><div class="find-me-title">这台电脑是</div>'
      +'<div class="find-me-name">'+esc(me.name||"（还没有设置昵称）")+'</div>'
      +'<div class="find-me-sub">'+esc(me.device||"")+(me.ip?" · "+esc(me.ip):"")+'</div>'
      +'<div class="find-me-hint">'+esc(fromName||"有同事")+' 正在找这台电脑 · 点击任意位置关闭</div></div>';
    el.classList.add("show");
    clearTimeout(el._t);el._t=setTimeout(()=>el.classList.remove("show"),10000);
    for(let i=0;i<3;i++)setTimeout(()=>beep(880),150+i*450);
  }

  /* ---- 我的设备 + 剪贴板接力 ---- */
  const KEY_MYDEV="lanmate.myDevices";
  function myDevices(){const v=loadJSON(KEY_MYDEV,[]);return Array.isArray(v)?v:[]}
  function isMyDevice(id){return myDevices().indexOf(id)>=0}
  window.toggleMyDevice=function(id){
    const list=myDevices(),m=M(id)||{},i=list.indexOf(id);
    if(i>=0)list.splice(i,1);else list.push(id);
    saveJSON(KEY_MYDEV,list);
    showToast(i>=0?("已取消："+(m.name||"对方")+" 不再是「我的设备」"):("已把 "+(m.name||"对方")+" 设为「我的设备」，两边可以直接互发剪贴板"));
    if(typeof renderMachineDetail==="function")renderMachineDetail();
  };
  const _renderMachineDetail=window.renderMachineDetail;
  window.renderMachineDetail=function(){
    if(typeof _renderMachineDetail==="function")_renderMachineDetail();
    const b=byId("mydevBtn");
    if(b)b.textContent=isMyDevice(b.dataset.id)?"⭐ 已是我的设备（点击取消）":"☆ 设为我的设备";
  };
  const CLIP_MAX=20000;
  async function clipWrite(text){
    try{await navigator.clipboard.writeText(text);return true}
    catch(e){return false}
  }
  window.sendClipboard=function(id){
    const m=M(id);if(!m)return;
    if(!m.online){showToast(m.name+" 已离线");return}
    if(!isMyDevice(id)){showToast("先把 "+m.name+" 设为「我的设备」，再发剪贴板");return}
    if(!navigator.clipboard||!navigator.clipboard.readText){showToast("当前系统不支持读取剪贴板");return}
    navigator.clipboard.readText().then(async text=>{
      text=String(text||"").trim();
      if(!text){showToast("剪贴板里没有文字");return}
      if(text.length>CLIP_MAX){showToast("剪贴板内容太长（最多 2 万字）");return}
      await ctlSend(id,"CLIP|"+text,"剪贴板已发到 "+m.name+"，那边可以直接粘贴");
    }).catch(()=>showToast("读取剪贴板失败，请点一下窗口后再试"));
  };
  function clipIncoming(p,text){
    if(text.length>CLIP_MAX)return;
    const name=p.from_name||"对方";
    /* 只有「我的设备」且身份经过验证的发来才直接写剪贴板；其余一律让本人点一下再写入 */
    if(isMyDevice(p.from)&&p.verified){
      clipWrite(text).then(ok=>{if(ok)showToast("已收到 "+name+" 发来的剪贴板，可以直接粘贴")});
      return;
    }
    /* 不是「我的设备」发来的：不直接改剪贴板，让本人点一下再写入 */
    showBanner(name+" 发来了剪贴板文字",text.slice(0,60),"success",()=>{
      clipWrite(text).then(ok=>showToast(ok?"已复制到剪贴板，可以直接粘贴":"复制失败，请点一下窗口后再试"));
    });
  }

  /* ---- 收取文件：请对方选择文件发回来 ---- */
  window.requestFiles=function(id){
    const m=M(id);if(!m)return;
    if(!m.online){showToast(m.name+" 已离线");return}
    modal("向 "+m.name+" 收取文件",
      '<div style="font-size:12px;color:var(--text-secondary)">对方会收到提示，由对方选择文件发回给你（文件会出现在你和他的聊天里）。</div>'
      +'<input id="freqLabel" maxlength="60" placeholder="要收取的内容，例如：本周工作周报" '+INPUT+'>',
      [{text:"取消"},{text:"发出收取请求",primary:true,onClick:mask=>{
        const label=(byId("freqLabel").value||"").trim()||"请把文件发给我";
        mask.remove();
        ctlSend(id,"FREQ|"+label,"已向 "+m.name+" 发出收取请求");
      }}]);
    setTimeout(()=>{const i=byId("freqLabel");if(i)i.focus()},50);
  };
  function fileRequest(p,label){
    const name=p.from_name||"对方",m=M(p.from);
    const body='<div style="font-size:13px;line-height:20px"><b>'+esc(name)+'</b> 向你收取文件：</div>'
      +'<div class="clip-text">'+esc(label||"请选择文件发回")+'</div>';
    showBanner(name+" 向你收取文件",label||"请选择文件发回","warn",()=>fileAskModal(p.from,name,body));
    fileAskModal(p.from,name,body);
  }
  function fileAskModal(from,name,body){
    modal("收取文件请求",body,[{text:"忽略"},{text:"选择文件发送",primary:true,onClick:mask=>{
      mask.remove();
      const m=M(from);
      if(!m||!m.online){showToast(name+" 已离线，无法回传");return}
      if(typeof sendFileTo==="function")sendFileTo(m);
    }}]);
  }

  /* ---- 远程锁屏 / 关机：对方点了确认才会执行 ---- */
  window.askPower=function(id,kind){
    const m=M(id);if(!m)return;
    if(!m.online){showToast(m.name+" 已离线");return}
    ctlSend(id,"POWER|"+kind,"已向 "+m.name+" 发出"+(kind==="off"?"关机":"锁屏")+"请求，对方确认后才会执行");
  };
  function powerIncoming(p,kind){
    const name=p.from_name||"对方",off=kind==="off";
    const mask=modal(off?"请求关闭这台电脑":"请求锁定这台电脑",
      '<div style="font-size:14px;line-height:22px"><b>'+esc(name)+'</b> 请求'+(off?"关闭":"锁定")+'这台电脑。</div>'
      +'<div style="font-size:12px;color:var(--text-tertiary)">'+(off?"关机前请先保存手头的工作；未保存的内容会丢失。":"锁定后需要输入本机的登录密码才能继续使用。")+'</div>',
      [{text:"取消",primary:!off},{text:off?"确认关机":"确认锁屏",primary:off,onClick:mask=>{
        mask.remove();
        invoke(off?"power_off":"lock_screen").catch(e=>showToast("执行失败："+e));
      }}]);
    if(off){
      /* 关机请求不会自己执行，60 秒没人理就自动收起 */
      setTimeout(()=>mask.remove(),60000);
    }
  }

  /* ---- 公共聊天室：消息发给当前所有在线同事，不经过服务器，不保存到对方的聊天记录 ---- */
  const KEY_ROOM="lanmate.room",KEY_POLL="lanmate.polls",KEY_VOTED="lanmate.myVotes";
  let roomMsgs=loadJSON(KEY_ROOM,[]);if(!Array.isArray(roomMsgs))roomMsgs=[];
  let polls=loadJSON(KEY_POLL,[]);if(!Array.isArray(polls))polls=[];
  let myVotes=loadJSON(KEY_VOTED,{})||{};
  let roomUnread=0;
  function roomBadge(){
    const b=byId("navBadgeRoom");
    if(!b)return;
    b.textContent=roomUnread>99?"99+":roomUnread;
    b.classList.toggle("show",roomUnread>0);
  }
  const _updateStatusbar=window.updateStatusbar;
  window.updateStatusbar=function(){
    if(typeof _updateStatusbar==="function")_updateStatusbar();
    roomBadge();
  };
  function roomRender(){
    const box=byId("roomStream");if(!box)return;
    const stick=box.scrollHeight-box.scrollTop-box.clientHeight<80;
    box.innerHTML=roomMsgs.slice(-300).map(m=>'<div class="room-msg"><div class="avatar sm" style="background:'+avColor(m.by||"?")+'">'+esc((m.by||"?").charAt(0))+'</div>'
      +'<div class="room-body"><div class="room-meta"><b>'+esc(m.by||"同事")+'</b><span class="m-time">'+hhmm(m.ts)+'</span></div>'
      +'<div class="room-text">'+esc(m.text)+'</div></div></div>').join("")
      ||'<div class="empty-state"><span class="cat">💬</span>还没有人说话，发第一条吧<br><span style="font-size:12px">只发给当前在线的同事，不经过任何服务器</span></div>';
    if(stick)box.scrollTop=box.scrollHeight;
    const cnt=byId("roomMembers");
    if(cnt)cnt.textContent="在线 "+(MACHINES.filter(m=>m.online).length+1)+" 人";
  }
  window.roomSend=function(){
    const el=byId("roomInput");if(!el)return;
    const text=(el.value||"").replace(/\s+$/,"").trim();
    if(!text)return;
    if(text.length>2000){showToast("内容太长，请分几条发送");return}
    el.value="";
    roomMsgs.push({by:me.name||"我",text,ts:Date.now()});
    saveJSON(KEY_ROOM,roomMsgs.slice(-300));
    roomRender();
    ctlBroadcast("ROOM|"+text);
  };
  function inRoomView(){return (state.page==="chat"&&state.chatTab==="room")||state.page==="room"}
  window.roomRefresh=function(){roomRender();pollRender()};
  function roomIncoming(p,text){
    roomMsgs.push({by:p.from_name||"同事",text,ts:Date.now()});
    saveJSON(KEY_ROOM,roomMsgs.slice(-300));
    if(inRoomView()){roomUnread=0;roomRender()}
    else roomUnread++;
    roomBadge();
    if(me.name&&text.indexOf("@"+me.name)>=0){
      beep(880);
      showBanner((p.from_name||"同事")+" 在聊天室 @ 了你",text.slice(0,80),"brand",()=>showPage("room"));
    }
  }
  const _showPage=window.showPage;
  window.showPage=function(id){
    if(id==="room"){state.chatTab="room"}
    if(typeof _showPage==="function")_showPage(id);
    if(inRoomView()){roomUnread=0;roomBadge();roomRender();pollRender()}
  };
  /* 点击聊天页「聊天室」Tab 时清零未读并立即渲染（内联监听先更新 state.chatTab） */
  $$(".chat-tab").forEach(t=>t.addEventListener("click",()=>{
    if(state.chatTab==="room"){roomUnread=0;roomBadge();roomRender();pollRender()}
  }));
  roomBadge();
  (function(){
    const el=byId("roomInput");
    if(el)el.addEventListener("keydown",ev=>{
      if(ev.key==="Enter"&&!ev.shiftKey){ev.preventDefault();roomSend()}
    });
  })();

  /* ---- 投票与接龙：发起人负责统计，结果实时同步给所有人 ---- */
  function uid(){return "k"+Date.now().toString(36)+Math.random().toString(16).slice(2,6)}
  function pollRender(){
    const box=byId("roomPolls");if(!box)return;
    box.innerHTML=polls.filter(p=>p&&p.id).map(p=>{
      const mine=p.owner===me.id,total=p.opts.reduce((a,o)=>a+(o.n||0),0);
      const opts=p.opts.map((o,i)=>{
        if(p.kind==="chain")
          return '<div class="poll-opt locked"><span class="poll-t">'+(i+1)+'. <b>'+esc(o.by||"")+'</b>'+(o.t?"："+esc(o.t):"")+'</span></div>';
        const pct=total?Math.round(100*(o.n||0)/total):0;
        return '<div class="poll-opt'+(p.closed?" locked":(myVotes[p.id]===i?" on":""))+'" onclick="pollPick(\''+p.id+"',"+i+')">'
          +'<div class="poll-bar"><i style="width:'+pct+'%"></i></div>'
          +'<span class="poll-t">'+esc(o.t)+'</span><span class="poll-n">'+(o.n||0)+' 票 · '+pct+'%</span></div>';
      }).join("");
      const foot=p.closed
        ?'<div class="poll-foot"><span>已结束</span></div>'
        :'<div class="poll-foot"><span>'+(p.kind==="chain"?(p.opts.length+" 人已接龙"):(total+" 人已投票"))+'</span>'
          +(p.kind==="chain"?'<button class="btn btn-secondary btn-sm" onclick="chainJoin(\''+p.id+'\')">我要接龙</button>':"")
          +(mine?'<button class="btn btn-text btn-sm" onclick="pollClose(\''+p.id+'\')">结束</button>':"")
          +'</div>';
      return '<div class="poll-card"><div class="poll-title">'+(p.kind==="chain"?"🔗 ":"📊 ")+esc(p.q)+'</div>'
        +'<div class="poll-sub">'+esc(p.by||"同事")+' 发起 · '+hhmm(p.ts)+'</div>'+opts+foot+'</div>';
    }).join("")||'<div class="empty-state" style="padding:20px 10px"><span style="font-size:12px">还没有进行中的投票或接龙</span></div>';
  }
  function pollUpsert(p){
    const i=polls.findIndex(x=>x.id===p.id);
    if(i>=0){if((p.ts||0)>=(polls[i].ts||0))polls[i]=p}
    else polls.unshift(p);
    saveJSON(KEY_POLL,polls.slice(0,40));
    pollRender();
  }
  function pollForm(kind){
    const isPoll=kind==="poll";
    modal(isPoll?"发起投票":"发起接龙",
      '<div style="font-size:12px;color:var(--text-secondary)">'+(isPoll?"当前在线的同事都能看到并投票，结果实时统计。":"大家依次填上一项，适合报名、分工、报菜名。")+'</div>'
      +'<input id="pollQ" maxlength="60" placeholder="'+(isPoll?"问题，例如：午饭吃什么":"标题，例如：周五团建报名")+'" '+INPUT+'>'
      +(isPoll?'<textarea id="pollOpts" rows="5" placeholder="每行一个选项" style="width:100%;border:1px solid var(--border-default);border-radius:8px;padding:8px 10px;font-size:13px;font-family:var(--font);resize:none;outline:none"></textarea>':""),
      [{text:"取消"},{text:isPoll?"发起":"发起",primary:true,onClick:mask=>{
        const q=(byId("pollQ").value||"").trim();
        if(!q){showToast("请先填写"+(isPoll?"问题":"标题"));return}
        let opts=[];
        if(isPoll){
          opts=String(byId("pollOpts").value||"").split(/\r?\n/).map(s=>s.trim()).filter(Boolean).slice(0,12);
          if(opts.length<2){showToast("至少写两个选项");return}
          opts=opts.map(t=>({t,n:0}));
        }
        mask.remove();
        const p={id:uid(),kind,q,opts,by:me.name||"我",owner:me.id,ts:Date.now(),closed:false,voted:[]};
        pollUpsert(p);
        ctlBroadcast("POLL|"+JSON.stringify(p));
      }}]);
    setTimeout(()=>{const i=byId("pollQ");if(i)i.focus()},50);
  }
  window.pollNewOpen=function(){pollForm("poll")};
  window.chainNewOpen=function(){pollForm("chain")};
  window.pollPick=function(id,idx){
    const p=polls.find(x=>x.id===id);
    if(!p||p.closed)return;
    if(p.owner===me.id){showToast("这是自己发起的投票，等同事来投吧");return}
    if(myVotes[id]!==undefined){showToast("你已经投过票了");return}
    if(!M(p.owner)||!M(p.owner).online){showToast("发起人已离线，暂时无法投票");return}
    myVotes[id]=idx;saveJSON(KEY_VOTED,myVotes);pollRender();
    invoke("send_chat",{peerId:p.owner,text:"CTL|VOTE|"+id+"|"+idx}).catch(()=>showToast("投票没有送达"));
  };
  window.chainJoin=function(id){
    const p=polls.find(x=>x.id===id);
    if(!p||p.closed)return;
    modal("参加接龙："+p.q,'<input id="joinText" maxlength="60" placeholder="写上你的那一项，例如：张三 · 负责订会议室" '+INPUT+'>',
      [{text:"取消"},{text:"接龙",primary:true,onClick:mask=>{
        const t=(byId("joinText").value||"").trim();
        if(!t){showToast("请先填写内容");return}
        mask.remove();
        if(!M(p.owner)||!M(p.owner).online){showToast("发起人已离线，暂时无法接龙");return}
        invoke("send_chat",{peerId:p.owner,text:"CTL|JOIN|"+id+"|"+t}).catch(()=>showToast("接龙没有送达"));
      }}]);
    setTimeout(()=>{const i=byId("joinText");if(i)i.focus()},50);
  };
  window.pollClose=function(id){
    const p=polls.find(x=>x.id===id);
    if(!p||p.owner!==me.id)return;
    p.closed=true;p.ts=Date.now();
    saveJSON(KEY_POLL,polls);pollRender();
    ctlBroadcast("POLL|"+JSON.stringify(p));
  };
  function voteIncoming(p,id,idx){
    const mine=polls.find(x=>x.id===id&&x.owner===me.id);
    if(!mine||mine.closed||(mine.voted||[]).indexOf(p.from)>=0)return;
    if(!mine.opts[idx])return;
    mine.voted=(mine.voted||[]).concat([p.from]);
    mine.opts[idx].n=(mine.opts[idx].n||0)+1;
    mine.ts=Date.now();
    saveJSON(KEY_POLL,polls);pollRender();
    ctlBroadcast("POLL|"+JSON.stringify(mine));
  }
  function joinIncoming(p,id,text){
    const mine=polls.find(x=>x.id===id&&x.owner===me.id);
    if(!mine||mine.closed)return;
    mine.opts.push({t:text,by:p.from_name||"同事"});
    mine.ts=Date.now();
    saveJSON(KEY_POLL,polls);pollRender();
    ctlBroadcast("POLL|"+JSON.stringify(mine));
  }
  /* 新上线的同事没看到之前发起的投票：把自己发起且还没结束的重发一份 */
  let knownPeers=null;
  setInterval(()=>{
    const ids=MACHINES.filter(m=>m.online).map(m=>m.id);
    if(!knownPeers){knownPeers={};ids.forEach(id=>{knownPeers[id]=1});return}
    ids.forEach(id=>{
      if(knownPeers[id])return;
      knownPeers[id]=1;
      polls.filter(p=>p.owner===me.id&&!p.closed&&p.id).forEach(p=>{
        invoke("send_chat",{peerId:id,text:"CTL|POLL|"+JSON.stringify(p)}).catch(()=>{});
      });
    });
  },3000);

  /* ---- 两机测速：请对方生成一份 16 MB 的临时数据，下载计时，测完两边自动清理 ---- */
  let speedRun=null;
  window.speedTest=function(id){
    const m=M(id);
    if(!m||!m.online){showToast((m?m.name:"对方")+" 已离线，无法测速");return}
    if(speedRun){showToast("测速正在进行中");return}
    ctlSend(id,"SPEED","正在请 "+m.name+" 准备测速数据…");
    speedRun={peer:id,name:m.name,state:"wait",start:0,size:0,fid:"",
      timer:setTimeout(()=>{if(speedRun&&speedRun.state==="wait"){showToast("测速没有完成：对方没有响应");speedRun=null}},30000)};
  };
  function speedPrepare(p){
    invoke("speed_probe_create").then(o=>{
      invoke("send_chat",{peerId:p.from,text:"CTL|SPEED-READY|"+o.id+"|"+o.name+"|"+o.size}).catch(()=>{});
    }).catch(e=>showToast("无法生成测速数据："+e));
  }
  function speedStart(p,fid,name,size){
    if(!speedRun||speedRun.peer!==p.from)return;   // 只认自己发起的那次测速
    clearTimeout(speedRun.timer);
    speedRun.state="run";speedRun.fid=fid;speedRun.size=+size||0;speedRun.start=Date.now();
    startDownload(p.from,fid,name,true);
    speedRun.timer=setTimeout(()=>{if(speedRun&&speedRun.state==="run"){showToast("测速没有完成：下载超时");speedRun=null}},90000);
  }
  listen("download-done",ev=>{
    const d=ev.payload||{};
    if(!speedRun||speedRun.state!=="run"||d.id!==speedRun.fid)return;
    const run=speedRun;speedRun=null;
    clearTimeout(run.timer);
    /* 测完就清理：告诉对方删掉临时数据，自己删掉下载下来的那一份 */
    const finish=()=>{
      invoke("send_chat",{peerId:run.peer,text:"CTL|SPEED-DONE"}).catch(()=>{});
      if(d.path)invoke("speed_file_delete",{path:d.path}).catch(()=>{});
      /* 测速数据是临时的：把传输记录里那一行也去掉 */
      try{
        const i=TRANSFERS.done.findIndex(x=>x.name===run.name);
        if(i>=0){TRANSFERS.done.splice(i,1);if(typeof renderTransfers==="function")renderTransfers();}
      }catch(e){}
    };
    if(!d.ok){showToast("测速没有完成："+(d.error||"下载失败"));finish();return}
    const secs=Math.max(0.05,(Date.now()-run.start)/1000);
    const mbps=run.size/1048576/secs;
    if(window.__ivTrace)window.__ivTrace("iv-speed:"+mbps.toFixed(1));
    modal("测速结果",
      '<div style="font-size:13px;line-height:22px">从 <b>'+esc(run.name)+'</b> 的电脑下载 '+(run.size/1048576).toFixed(0)+' MB，用时 '+secs.toFixed(1)+' 秒。</div>'
      +'<div style="font-size:32px;font-weight:700;color:var(--brand-600)">'+mbps.toFixed(1)+' MB/s</div>'
      +'<div style="font-size:12px;color:var(--text-tertiary);line-height:18px">约 '+Math.round(mbps*8)+' Mbps。速度取决于两台电脑之间最慢的一环（网线、交换机或 Wi-Fi）；走 Wi-Fi 时离路由器近一些再测会更准。</div>',
      [{text:"知道了",primary:true}]);
    finish();
  });
  function speedFinish(){
    invoke("speed_probe_remove").catch(()=>{});
  }

  /* ---- 手机扫码取文件：把文件站的浏览器地址画成二维码，地址变了跟着换 ---- */
  let qrLast="";
  function renderQr(){
    const el=byId("browserUrl"),box=byId("qrBox");
    const url=(el&&el.textContent||"").trim();
    if(!box||!url||url===qrLast||url==="—")return;
    qrLast=url;
    invoke("qr_svg",{text:url}).then(svg=>{if(qrLast===url)box.innerHTML=svg}).catch(()=>{});
  }
  (function(){
    const hint=byId("browserHint");
    if(!hint)return;
    const box=document.createElement("div");
    box.id="qrBox";
    box.title="手机扫码打开";
    box.style.cssText="width:96px;height:96px;flex:0 0 auto;margin-left:auto;background:#fff;border:1px solid var(--border-default);border-radius:8px;padding:4px";
    hint.appendChild(box);
    const el=byId("browserUrl");
    if(el)new MutationObserver(renderQr).observe(el,{childList:true,characterData:true,subtree:true});
    renderQr();
  })();

  /* ---- 大屏模式：接电视或投影的电脑打开全屏窗口；聊天室消息变成弹幕，照片全屏展示（页面 wall.html） ---- */
  async function wallSetLabel(){
    const b=byId("wallBtn");
    if(!b)return;
    let open=false;
    try{open=!!(await invoke("wall_is_open"))}catch(e){}
    b.textContent=open?"🖥 关闭大屏模式":"🖥 大屏模式";
    return open;
  }
  window.wallToggle=async function(){
    if(await wallSetLabel())invoke("wall_close").catch(()=>{});
    else invoke("wall_open").catch(e=>showToast("无法打开大屏模式："+e));
    setTimeout(wallSetLabel,600);
  };
  (function(){setInterval(wallSetLabel,3000)})();
  window.wallSendPhotos=async function(){
    const ids=MACHINES.filter(m=>m.online&&m.id!==me.id).map(m=>m.id);
    if(!ids.length){showToast("没有在线的同事");return}
    await refreshMe();
    const myBase="http://"+me.ip+":"+me.httpPort;
    const pick=(target)=>{
      T.dialog.open({multiple:true,title:"选择要投到大屏的照片",filters:[{name:"图片",extensions:["png","jpg","jpeg","gif","webp","bmp"]}]}).then(async paths=>{
        if(!paths)return;
        const list=Array.isArray(paths)?paths:[paths];
        let sent=0;
        for(const p of list){
          const r=await invoke("offer_add",{path:p}).catch(()=>null);
          if(!r)continue;
          const res=await invoke("send_chat",{peerId:target,text:"CTL|WALLIMG|"+r.id+"|"+r.name+"|"+myBase}).catch(()=>null);
          if(res&&res.ok)sent++;
        }
        showToast(sent?("已把 "+sent+" 张照片投到 "+((M(target)||{}).name||"大屏")):"照片没有投出去：对方可能已离线");
      }).catch(()=>{});
    };
    if(ids.length===1){pick(ids[0]);return}
    modal("投到哪台机器的大屏？",'<div style="font-size:12px;color:var(--text-secondary)">对方开着「大屏模式」时照片会立即全屏显示；没开的话，对方打开后也能看到最后投来的照片。</div><div id="wallTargets" style="display:flex;flex-direction:column;gap:6px"></div>',
      [{text:"取消"}]);
    const box=byId("wallTargets");
    ids.forEach(id=>{
      const m=M(id)||{};
      const b=document.createElement("button");
      b.className="btn btn-secondary btn-sm";
      b.style.textAlign="left";
      b.textContent=m.name||id;
      b.onclick=()=>{b.closest(".modal-mask").remove();pick(id)};
      box.appendChild(b);
    });
  };

  /* ---- 共享画板（你画我猜）：聊天室页打开，笔画实时同步；画的人私密输入题目，猜中自动庆祝 ----
     坐标统一用 0-9999 的归一化值，和窗口大小无关；笔画按 200 毫秒一批发送。 */
  const BOARD_COLORS=["#4A2E15","#D93A2B","#2F6ED9","#2E9E5B","#8A4FD9","#D98A1F"];
  let boardShown=false,boardWord="",boardColor=0,boardStrokes=new Map(),boardLastRight="";
  let boardCanvas=null,boardCtx=null,boardPending=null,boardFlushTimer=0;
  function boardNorm(ev){const r=boardCanvas.getBoundingClientRect();return [Math.round((ev.clientX-r.left)/r.width*9999),Math.round((ev.clientY-r.top)/r.height*9999)]}
  function boardPoint(x,y){const r=boardCanvas.getBoundingClientRect();return [x/9999*r.width,y/9999*r.height]}
  function boardLine(st,pts){
    if(!boardCtx||!st||!st.pts.length||!pts.length)return;
    boardCtx.strokeStyle=BOARD_COLORS[st.color%BOARD_COLORS.length];
    boardCtx.lineWidth=(st.width||2)*2;
    boardCtx.lineCap="round";boardCtx.lineJoin="round";
    boardCtx.beginPath();
    const all=st.pts.concat(pts);
    for(let i=st.pts.length-1;i<all.length;i++){const a=boardPoint(all[i-1][0],all[i-1][1]),b=boardPoint(all[i][0],all[i][1]);boardCtx.moveTo(a[0],a[1]);boardCtx.lineTo(b[0],b[1])}
    boardCtx.stroke();
    st.pts=st.pts.concat(pts);
  }
  function boardApply(sid,color,width,pts){
    if(!pts||!pts.length)return;
    let st=boardStrokes.get(sid);
    if(!st){st={color:color||0,width:width||2,pts:[]};boardStrokes.set(sid,st)}
    boardLine(st,pts);
  }
  function boardParsePts(s){
    return String(s||"").split(";").map(p=>p.split(",").map(Number)).filter(a=>a.length===2&&a.every(n=>Number.isFinite(n)))
  }
  function boardSend(sid,color,width,pts,pending){
    const body=pts.map(p=>p[0]+","+p[1]).join(";");
    ctlBroadcast("DRAW|"+pending+"|"+sid+"|"+(color||0)+"|"+(width||2)+"|"+body);
  }
  function boardFlush(){
    if(!boardPending||!boardPending.pts.length)return;
    const p=boardPending;boardPending=null;
    boardSend(p.sid,p.color,p.width,p.pts,"P");
    boardPending=p;boardPending.pts=[];
  }
  function boardFeed(pts,isStart){
    if(!boardCanvas)return;
    if(!isStart&&!boardPending)return;
    if(isStart){
      const sid="s"+Date.now().toString(36)+Math.random().toString(16).slice(2,6);
      boardPending={sid,color:boardColor,width:2,pts:[]};
      boardApply(sid,boardColor,2,pts);
      boardSend(sid,boardColor,2,pts,"S");
      return;
    }
    boardApply(boardPending.sid,boardPending.color,boardPending.width,pts);
    boardPending.pts=boardPending.pts.concat(pts);
  }
  function boardEnd(){
    if(!boardPending)return;
    const p=boardPending;boardPending=null;
    boardSend(p.sid,p.color,p.width,[],"E");
  }
  function boardWire(){
    boardCanvas=byId("drawCanvas");if(!boardCanvas)return;
    boardCtx=boardCanvas.getContext("2d");
    let drawing=false;
    boardCanvas.addEventListener("pointerdown",ev=>{
      ev.preventDefault();drawing=true;
      try{boardCanvas.setPointerCapture(ev.pointerId)}catch(e){}
      boardFeed([boardNorm(ev)],true);
    });
    boardCanvas.addEventListener("pointermove",ev=>{if(drawing)boardFeed([boardNorm(ev)],false)});
    const stop=()=>{if(drawing){drawing=false;boardFlush();boardEnd()}};
    boardCanvas.addEventListener("pointerup",stop);
    boardCanvas.addEventListener("pointercancel",stop);
    clearInterval(boardFlushTimer);
    boardFlushTimer=setInterval(()=>{if(boardPending&&boardPending.pts.length)boardFlush()},200);
  }
  function boardRenderGuesses(list){
    const box=byId("drawGuesses");if(!box)return;
    box.innerHTML=list.slice(-8).map(g=>'<div style="font-size:12px;color:var(--text-secondary)"><b>'+esc(g.by)+'</b>：'+esc(g.text)+'</div>').join("")||'<div style="font-size:12px;color:var(--text-tertiary)">还没有人猜</div>';
  }
  window.boardOpen=function(){
    if(boardShown){
      const m=byId("drawBoardModal");
      if(m){m.classList.add("open");return}
      boardShown=false;   // 之前用 ✕ 关掉了：重开一个新的
    }
    boardShown=true;boardStrokes=new Map();
    const mask=modal("画板 · 你画我猜",
      '<div style="display:flex;gap:8px;align-items:center">'
      +'<input id="drawWord" type="password" maxlength="20" placeholder="题目（只有你自己看得到）" '+INPUT+'>'
      +'<span style="font-size:12px;color:var(--text-tertiary);white-space:nowrap">别人猜中会自动庆祝</span>'
      +'<button class="btn btn-secondary btn-sm" id="drawClear">清空</button></div>'
      +'<canvas id="drawCanvas" width="1560" height="900" style="width:100%;height:auto;border:1px solid var(--border-default);border-radius:10px;background:#fff;touch-action:none;cursor:crosshair"></canvas>'
      +'<div style="display:flex;gap:6px;align-items:center">'
      +BOARD_COLORS.map((c,i)=>'<button class="draw-color" data-c="'+i+'" style="width:22px;height:22px;border-radius:50%;border:2px solid '+(i===boardColor?"var(--brand-600)":"transparent")+';background:'+c+'"></button>').join("")
      +'<span style="flex:1"></span>'
      +'<input id="drawGuess" maxlength="40" placeholder="猜一猜…（Enter 发送）" '+INPUT+'>'
      +'<button class="btn btn-primary btn-sm" id="drawGuessSend">发送</button></div>'
      +'<div id="drawGuesses" style="max-height:84px;overflow:auto;display:flex;flex-direction:column;gap:2px"></div>',
      [{text:"关闭"}]);
    mask.id="drawBoardModal";
    wireBoardControls(mask);
    boardWire();
    boardRenderGuesses([]);
  };
  function wireBoardControls(mask){
    mask.addEventListener("click",ev=>{
      const c=ev.target.closest(".draw-color");
      if(c){boardColor=+c.dataset.c||0;mask.querySelectorAll(".draw-color").forEach(b=>b.style.borderColor=(+b.dataset.c===boardColor?"var(--brand-600)":"transparent"));return}
    });
    const word=byId("drawWord");
    if(word)word.addEventListener("input",ev=>{boardWord=ev.target.value||""});
    const clear=byId("drawClear");
    if(clear)clear.onclick=()=>{
      boardStrokes=new Map();
      if(boardCtx&&boardCanvas)boardCtx.clearRect(0,0,boardCanvas.width,boardCanvas.height);
      ctlBroadcast("DRAW|C");
    };
    const guess=byId("drawGuess");
    const send=()=>{
      const text=((guess&&guess.value)||"").trim();
      if(!text)return;
      if(guess)guess.value="";
      ctlBroadcast("DRAW|G|"+text);
      boardGuesses.push({by:me.name||"我",text});
      boardRenderGuesses(boardGuesses);
      boardCheckWord(text,myGuessName());
    };
    if(guess)guess.addEventListener("keydown",ev=>{if(ev.key==="Enter"){ev.preventDefault();send()}});
    const btn=byId("drawGuessSend");
    if(btn)btn.onclick=send;
  }
  const boardGuesses=[];
  function myGuessName(){return me.name||"我"}
  function boardCheckWord(text,by){
    const w=boardWord.trim();
    if(!w)return;
    if(text.trim().toLowerCase()===w.toLowerCase()){
      boardLastRight=w;
      const who=by||myGuessName();
      ctlBroadcast("DRAW|R|"+who+"|"+w);
      boardCelebrate(who,w);
    }
  }
  function boardCelebrate(by,word){
    const host=byId("drawBoardModal")||document.body;
    let el=byId("drawParty");
    if(!el){el=document.createElement("div");el.id="drawParty";el.style.cssText="position:absolute;inset:0;display:flex;align-items:center;justify-content:center;pointer-events:none;z-index:90";host.appendChild(el)}
    el.innerHTML='<div style="background:rgba(30,28,26,.92);color:#fff;border-radius:16px;padding:22px 34px;text-align:center"><div style="font-size:44px">🎉</div><div style="font-size:22px;font-weight:700;margin-top:6px">'+esc(by)+' 猜对了！</div><div style="font-size:16px;opacity:.85;margin-top:4px">题目：'+esc(word)+'</div></div>';
    setTimeout(()=>{if(el)el.innerHTML=""},8000);
    beep(880);
  }
  function boardIncoming(p,t){
    const a=t.split("|");
    const kind=a[1];
    if(!boardShown)return;   // 画板没打开：忽略笔画（画板是临时的）
    if(kind==="S")boardApply(a[2],+a[3],+a[4],boardParsePts(a[5]));
    else if(kind==="P")boardApply(a[2],0,0,boardParsePts(a[5]));
    else if(kind==="E"){/* 结束：无需处理 */}
    else if(kind==="C"){
      boardStrokes=new Map();
      if(boardCtx&&boardCanvas)boardCtx.clearRect(0,0,boardCanvas.width,boardCanvas.height);
    }
    else if(kind==="G"){
      const text=a.slice(2).join("|");
      boardGuesses.push({by:p.from_name||"同事",text});
      boardRenderGuesses(boardGuesses);
      boardCheckWord(text,p.from_name);
    }
    else if(kind==="R"){
      const who=a[2]||p.from_name||"有人";
      const word=a.slice(3).join("|");
      boardLastRight=word;
      boardCelebrate(who,word);
    }
  }
  /* 无人值守联测用：画一笔、设置题目、读取笔画数与最近一次猜中的题目 */
  window.__e2eBoardDraw=function(){
    if(!boardShown||!boardCanvas)return false;
    boardFeed([[200,200]],true);
    boardFeed([[8000,8000]],false);
    boardFlush();boardEnd();
    return true;
  };
  window.__e2eBoardWord=function(w){boardWord=String(w||"");const el=byId("drawWord");if(el)el.value=boardWord;return boardWord};
  window.__e2eBoardStrokes=function(){return boardStrokes.size};
  window.__e2eBoardLastRight=function(){return boardLastRight};

  /* ---- 统一接收控制消息 ---- */
  listen("ctl-inbound",ev=>{
    const p=ev.payload||{};
    const t=String(p.text||"");
    if(t==="RING"){ringShow(p.from_name);return}
    if(t==="SPEED"){speedPrepare(p);return}
    if(t.indexOf("SPEED-READY|")===0){
      const a=t.split("|");
      speedStart(p,a[1],a[2],+a[3]);return;
    }
    if(t==="SPEED-DONE"){speedFinish();return}
    if(t.indexOf("DRAW|")===0){boardIncoming(p,t);return}
    if(t.indexOf("WALLIMG|")===0){
      /* 投到大屏的照片：记下来（大屏窗口打开时会读同一份记录）；大屏没开时提示一下 */
      const a=t.split("|");
      if(a.length>=4){
        try{
          const list=loadJSON("lanmate.wallPhotos",[]);
          list.push({url:a[3]+"/file/"+encodeURIComponent(a[1]),name:a[2],by:p.from_name||""});
          saveJSON("lanmate.wallPhotos",list.slice(-20));
        }catch(e){}
        wallSetLabel().then(open=>{
          if(!open)showBanner((p.from_name||"同事")+" 投来一张照片",(a[2]||"")+" · 打开「大屏模式」即可全屏查看","brand",()=>invoke("wall_open").catch(()=>{}));
        });
      }
      return;
    }
    if(t.indexOf("ROOM|")===0){roomIncoming(p,t.slice(5));return}
    if(t.indexOf("FREQ|")===0){fileRequest(p,t.slice(5));return}
    if(t.indexOf("CLIP|")===0){clipIncoming(p,t.slice(5));return}
    if(t.indexOf("POWER|")===0){powerIncoming(p,t.slice(6));return}
    if(t.indexOf("POLL|")===0){
      try{pollUpsert(JSON.parse(t.slice(5)))}catch(e){}
      return;
    }
    if(t.indexOf("VOTE|")===0){
      const a=t.split("|");voteIncoming(p,a[1],+a[2]);return;
    }
    if(t.indexOf("JOIN|")===0){
      const i=t.indexOf("|",5);
      joinIncoming(p,t.slice(5,i),t.slice(i+1));return;
    }
  });

  /* ---- 无人值守联测（启动参数 --e2e-interactive）：锁屏时鼠标点不了窗口，
     这里直接调用与点击完全相同的产品函数，并把进度写进页面固定位置供界面自动化读取 ---- */
  if(window.__E2E_INTERACTIVE__){
    const sleep=ms=>new Promise(r=>setTimeout(r,ms));
    const trace=s=>{
      window.__ivAll=(window.__ivAll||[]).concat(["E2E:"+s]);
      try{window.__e2eFlush(window.__ivAll)}catch(e){}
      try{
        let el=byId("e2eTrace");
        if(!el){el=document.createElement("div");el.id="e2eTrace";el.style.cssText="position:fixed;left:0;bottom:0;z-index:9999;font-size:10px;white-space:pre-wrap";document.body.appendChild(el)}
        const hist=(el.textContent||"").split("\n").filter(Boolean).slice(-14);
        hist.push("E2E:"+s);el.textContent=hist.join("\n");
      }catch(e){}
    };
    window.__ivTrace=trace;
    const clickInModal=text=>{
      const b=[...document.querySelectorAll(".modal-mask.open button")].find(x=>x.textContent.trim()===text);
      if(b)b.click();
      return !!b;
    };
    (async()=>{
      try{
        /* 重启后的那一轮：只打开与探针的聊天，报告聊天记录里的抖动和语音是否还在 */
        if(localStorage.getItem("nvE2EPhase")==="history"){
          localStorage.removeItem("nvE2EPhase");
          for(let i=0;i<40&&!MACHINES.some(m=>m.name==="测试-悟空");i++)await sleep(500);
          const q=MACHINES.find(m=>m.name==="测试-悟空");
          if(q){openChatWith(q.id);await sleep(1500)}
          const t=document.body.innerText;
          trace("iv-history:"+((t.indexOf("你向对方发送了一个抖动")>=0&&t.indexOf("向你发送了一个抖动")>=0)?"nudge-ok":"nudge-missing")
            +"/"+((t.indexOf("2″")>=0&&t.indexOf("3″")>=0)?"voice-ok":"voice-missing"));
          return;
        }
        for(let i=0;i<40&&!MACHINES.some(m=>m.name==="测试-悟空");i++)await sleep(500);
        const p=MACHINES.find(m=>m.name==="测试-悟空");
        if(!p){trace("iv-ERR:no-peer");return}
        trace("iv-peer");
        /* 探针回发的消息可能在后面的操作期间到达：一开始就盯着，逐个确认，并关掉挡住界面的整屏提示和弹窗 */
        const seen={};
        let finishWatch=()=>{};
        const watched=new Promise(r=>{finishWatch=r});
        (async()=>{
          const deadline=Date.now()+150000;
          while(Date.now()<deadline){
            const txt=document.body.innerText;
            const layer=byId("findMeLayer");
            if(!seen.ring&&layer&&layer.classList.contains("show")){
              seen.ring=1;
              trace("iv-ring:"+(txt.indexOf("这台电脑是")>=0));
              layer.click();
            }
            if(!seen.room&&roomMsgs.some(m=>m.text==="大家好，这是聊天室联测")){seen.room=1;trace("iv-room-in")}
            if(!seen.freq&&txt.indexOf("向你收取文件")>=0&&txt.indexOf("本周周报")>=0){
              seen.freq=1;trace("iv-freq:"+clickInModal("忽略"));
            }
            if(!seen.clip&&txt.indexOf("发来了剪贴板文字")>=0){seen.clip=1;trace("iv-clip")}
            if(!seen.power&&txt.indexOf("请求锁定这台电脑")>=0){
              seen.power=1;trace("iv-power:"+clickInModal("取消"));
            }
            if(!seen.tally&&polls.some(q=>(q.opts||[]).some(o=>o.n>=1))){seen.tally=1;trace("iv-tally")}
            if(!seen.join&&polls.some(q=>q.kind==="chain"&&(q.opts||[]).some(o=>o.by))){seen.join=1;trace("iv-chain-joined")}
            if(!seen.speedRes&&txt.indexOf("测速结果")>=0){seen.speedRes=1;clickInModal("知道了")}
            if(seen.ring&&seen.room&&seen.freq&&seen.clip&&seen.power&&seen.tally&&seen.join){trace("iv-done");break}
            await sleep(500);
          }
          trace("iv-end:"+Object.keys(seen).join(","));
          finishWatch();
        })();
        openChatWith(p.id);await sleep(800);
        trace("iv-chat:"+(state.page==="chat"&&activeSessionObj()?"ok":"no-session"));
        sendNudge();await sleep(1200);
        trace("iv-nudge:"+SESSIONS.some(s=>(s.messages||[]).some(m=>m.text==="你向对方发送了一个抖动")));
        trace("iv-voice-begin:"+(navigator.mediaDevices?"md":"no-md")+"/"+(window.MediaRecorder?"mr":"no-mr"));
        if(typeof window.__e2eVoiceHold==="function"){
          /* 录音拿不到麦克风时会一直等权限提示：最多等 12 秒就继续往下测 */
          const held=await Promise.race([
            window.__e2eVoiceHold(2200).then(()=> "ok",e=>"EX:"+String((e&&e.message)||e).slice(0,60)),
            sleep(12000).then(()=>"timeout"),
          ]);
          trace("iv-voice-hold:"+held);
        }
        await sleep(2500);
        trace("iv-voice:"+SESSIONS.some(s=>(s.messages||[]).some(m=>m.type==="voice")));
        /* 机器详情卡片上的互动入口 */
        showPage("machines");state.selectedMachine=p.id;renderMachines();await sleep(400);
        findMachine(p.id);await sleep(400);
        toggleMyDevice(p.id);await sleep(300);
        trace("iv-mydev:"+isMyDevice(p.id));
        toggleMyDevice(p.id);await sleep(300);   // 再取消一次，后面的剪贴板提示才走「让本人确认」那条路
        trace("iv-mydev-off:"+!isMyDevice(p.id));
        requestFiles(p.id);await sleep(300);
        const lab=byId("freqLabel");if(lab)lab.value="联测收取请求";
        const sent=clickInModal("发出收取请求");
        await sleep(500);
        askPower(p.id,"lock");await sleep(300);
        askPower(p.id,"off");await sleep(400);
        speedTest(p.id);await sleep(400);
        /* 文件站页面的二维码：地址变成可用值后应画出二维码 */
        showPage("files");await sleep(1200);
        const qr=byId("qrBox");
        trace("iv-qr:"+!!(qr&&qr.querySelector("svg")));
        showPage("machines");await sleep(200);
        /* 大屏模式：打开后应出现独立的大屏窗口；探针稍后发来的聊天室消息和照片会显示在里面 */
        invoke("wall_open").catch(()=>{});
        await sleep(1200);
        trace("iv-wall-open:"+(await invoke("wall_is_open").catch(()=>false)));
        /* 共享画板：打开画板、设私密题目、画一笔；探针稍后发来的笔画和猜测在收尾阶段核对 */
        boardOpen();await sleep(400);
        window.__e2eBoardWord("苹果");
        const drew=window.__e2eBoardDraw?window.__e2eBoardDraw():false;
        window.__ivBoardOk=!!(byId("drawCanvas")&&drew);   // 收尾阶段再记进进度（进度只保留最近十几行）
        trace("iv-card:"+sent);
        /* 公共聊天室 + 投票 */
        showPage("room");await sleep(300);
        const ri=byId("roomInput");ri.value="房间消息联测";roomSend();await sleep(800);
        trace("iv-room:"+roomMsgs.some(m=>m.text==="房间消息联测"));
        pollNewOpen();await sleep(300);
        byId("pollQ").value="午饭吃什么";
        byId("pollOpts").value="面条\n饺子";
        const polled=clickInModal("发起");
        await sleep(900);
        trace("iv-poll:"+polled);
        /* 接龙：发起后等探针接上一项 */
        chainNewOpen();await sleep(300);
        byId("pollQ").value="周五团建报名";
        const chained=clickInModal("发起");
        await sleep(600);
        trace("iv-chain:"+chained);
        localStorage.setItem("nvE2EPhase","history");
        await watched;
        /* 留出时间让最后几条消息（弹幕、投来的照片、画板笔画与猜测）到达并显示，再关大屏 */
        await sleep(6000);
        trace("iv-board:"+!!window.__ivBoardOk);
        /* 网卡选择：能列出本机网卡；切到某块网卡后对外地址随之变化；恢复自动 */
        let nicListed=false,nicSwitched=false;
        try{
          const nics=await invoke("list_net_interfaces");
          nicListed=Array.isArray(nics)&&nics.length>=1;
          if(nicListed){
            await invoke("set_bind_ip",{ip:nics[0].ip});
            const info1=await invoke("get_self_info");
            const bind1=await invoke("get_bind_ip");
            await invoke("set_bind_ip",{ip:""});
            const bind2=await invoke("get_bind_ip");
            nicSwitched=(info1.addr===nics[0].ip)&&bind1===nics[0].ip&&bind2==="";
          }
        }catch(e){}
        trace("iv-nic-list:"+nicListed);
        trace("iv-nic-set:"+nicSwitched);
        const t2=Date.now()+60000;
        while(Date.now()<t2){
          if(!seen.side&&window.__e2eBoardStrokes&&window.__e2eBoardStrokes()>=2){seen.side=1;trace("iv-draw-side:"+window.__e2eBoardStrokes())}
          if(!seen.rightOk&&window.__e2eBoardLastRight&&window.__e2eBoardLastRight()){seen.rightOk=1;trace("iv-draw-right:"+window.__e2eBoardLastRight())}
          if(seen.side&&seen.rightOk)break;
          await sleep(500);
        }
        await sleep(1000);
        invoke("wall_close").catch(()=>{});
        let wallClosed=false;
        for(let i=0;i<100;i++){
          await sleep(300);
          try{wallClosed=!(await invoke("wall_is_open"))}catch(e){wallClosed=true}
          if(wallClosed)break;
        }
        trace("iv-wall-closed:"+wallClosed);
      }catch(e){trace("iv-EX:"+String((e&&e.message)||e).slice(0,80))}
    })();
  }
})();
