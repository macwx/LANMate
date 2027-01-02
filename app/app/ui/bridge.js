/* ================= LanMate · Tauri 桥接层（v0.2） =================
   有 window.__TAURI__ 时以真实核心数据驱动 UI；无则保留演示数据（浏览器预览） */
(async function(){
  /* ---- 3. 表情面板（Emoji + 表情包图片，图片点击即以图片消息发送） ---- */
  const EMOJIS="😀 😁 😂 🤣 😊 😍 😘 😜 🤔 😎 😭 😡 👍 👏 🙏 💪 🎉 🔥 ❤️ 💔 🌹 ⭐ ✨ 🌈 ☀️ 🍕 🍰 ☕ 🍺 ⚽ 🚗 ✈️ 🐱 🐶 🌸 🍀 🎁 🎵 😄 😅 🙂 🙃 😉 😝 🥳 😴 🥺 😱 🤯 🥱 😇 🤝 ✌️ 🤙 👀 💯 ❗ ❓ 🕐 📌 📎 🎈 🎊 🍀".split(" ");
  const PACKS=window.__EMOJI_MANIFEST__||{};
  const PACK_NAMES={dog:"狗头",huai:"坏笑",huaiGif:"坏笑动图",qq:"QQ 经典",qqPng:"QQ 静态",tieba:"贴吧",weibo:"微博",xiaoren:"小人"};
  let epTab="emoji", epPack=Object.keys(PACKS)[0]||null;
  function buildEmojiPanel(p){
    const tabs=['<div class="emoji-tabs"><button type="button" class="emoji-tab'+(epTab==="emoji"?" on":"")+'" data-et="1">😀 Emoji</button>'];
    Object.keys(PACKS).forEach(k=>{
      tabs.push('<button type="button" class="emoji-tab'+(epTab==="pack"&&epPack===k?" on":"")+'" data-ep="'+k+'">'+(PACK_NAMES[k]||k)+'</button>');
    });
    tabs.push('</div>');
    let body;
    if(epTab==="emoji"){
      body='<div class="ep-grid">'+EMOJIS.map(e=>'<button type="button" data-e="'+e+'">'+e+'</button>').join("")+'</div>';
    }else{
      const files=PACKS[epPack]||[];
      body='<div class="ep-imggrid">'+files.map(f=>
        '<img loading="lazy" src="emoji/'+epPack+'/'+encodeURIComponent(f)+'" data-en="'+f+'" title="'+(PACK_NAMES[epPack]||epPack)+'">'
      ).join("")+'</div>';
    }
    p.innerHTML=tabs.join("")+body;
  }
  window.toggleEmojiPanel=function(){
    const p=document.getElementById("emojiPanel");
    if(!p)return;
    if(p.classList.contains("open")){p.classList.remove("open");return}
    if(!p.dataset.built){
      buildEmojiPanel(p);
      p.addEventListener("click",async ev=>{
        // 阻断冒泡：下方 buildEmojiPanel 重写 innerHTML 会把事件 target 脱离 DOM，
        // 若冒泡到 document 的"点外关闭"监听器，closest("#emojiPanel") 会误判为外部点击而关掉面板
        ev.stopPropagation();
        const et=ev.target.closest(".emoji-tab");
        if(et){
          if(et.dataset.et){epTab="emoji"}
          else{epTab="pack";epPack=et.dataset.ep}
          buildEmojiPanel(p);return;
        }
        const b=ev.target.closest("button[data-e]");
        if(b){
          const input=$("#chatInput");
          const pos=input.selectionStart||input.value.length;
          input.setRangeText(b.dataset.e,pos,pos,"end");
          input.focus();return;
        }
        const im=ev.target.closest("img[data-en]");
        if(im){
          p.classList.remove("open");
          const s=(state.chatTab==="msg")?activeSessionObj():null;
          if(!s){showToast("请先选择一个会话再发表情");return}
          const m=M(s.peer);
          if(!m||!m.online){showToast("对方已离线，无法发表情");return}
          try{
            const res=await fetch(im.getAttribute("src"));
            if(!res.ok)throw new Error("资源加载失败 "+res.status);
            const blob=await res.blob();
            await pasteImageSend(new File([blob],im.dataset.en,{type:blob.type||"image/png"}),
              "表情 "+im.dataset.en);
          }catch(e){showToast("表情发送失败："+e)}
        }
      });
      p.dataset.built="1";
    }
    p.classList.add("open");
  };
  document.addEventListener("click",ev=>{
    const p=document.getElementById("emojiPanel");
    if(p&&p.classList.contains("open")&&!ev.target.closest("#emojiPanel")&&!ev.target.closest('[onclick*="toggleEmojiPanel"]'))
      p.classList.remove("open");
  });

  /* ---- 演示模式（--demo 启动参数注入 __DEMO_MODE__，用于 README 截图） ---- */
  if(window.__DEMO_MODE__){
    MACHINES.push(
      {id:"demo-wukong",name:"测试-悟空",host:"WK-QA-PROBE",ip:"192.168.150.121",group:"局域网",online:true,os:"Windows",version:"0.2.0",allowDeploy:false,share:true,unread:0},
      {id:"demo-hejun",name:"何俊沂",host:"DESK-OFFICE-02",ip:"192.168.150.122",group:"局域网",online:true,os:"Windows",version:"0.2.0",allowDeploy:false,share:true,unread:0});
    SESSIONS.push({id:"pdemo-wukong",peer:"demo-wukong",unread:0,pinned:false,messages:[
      {from:"peer",type:"text",text:"你好！LanMate装好了，局域网秒被发现 👍",time:"09:38"},
      {from:"me",type:"text",text:"嗯，比飞秋清爽多了。试试传文件？",time:"09:39"},
      {from:"peer",type:"file",file:{name:"机房部署清单.xlsx",size:"180.0 KB",fid:"demo-f1",dir:"in",state:"shared"},time:"09:40"},
      {from:"me",type:"text",text:"收到，我这边点下载就能拿了 👌",time:"09:41"},
    ]});
    TRANSFERS.done.push({id:"t1",dir:"out",name:"机房部署清单.xlsx",peer:"测试-悟空",size:"180.0 KB",day:"今天",time:"09:41"});
    TRANSFERS.active.push({id:"t2",dir:"in",name:"系统镜像 Win11-23H2.iso",peer:"何俊沂",size:"4.2 GB",pct:62,rate:"12.4 MB/s",eta:"剩余 3m"});
    SHARERS.push({mid:"demo-wukong",tree:{
      "/":[{n:"工具",d:1},{n:"驱动",d:1},{n:"网络诊断工具包.zip",s:"24 MB",t:"2026-11-26"},{n:"LanMate-0.2.0.exe",s:"12.4 MB",t:"2026-11-27"}],
      "/工具/":[{n:"ipscan.exe",s:"890 KB",t:"2026-10-12"},{n:"putty.zip",s:"3.2 MB",t:"2026-09-20"}],
      "/驱动/":[{n:"Realtek网卡驱动.zip",s:"58 MB",t:"2026-11-01"}]}});
    renderMachines();renderChat();renderTransfers();
    {const _dip=document.getElementById("stSelfIp");if(_dip)_dip.textContent="192.168.1.23"}
    openChatWith("demo-wukong");   // 打开悟空会话（聊天页右侧可见消息与输入区）
    // 修正在线人数徽标与昵称回填
    const fc=document.getElementById("fsOnlineCnt");if(fc)fc.textContent="1";
    const nick=document.getElementById("setNickname");if(nick)nick.value="清如许";
    updateStatusbar();
    renderFileStation();renderSharerList();renderFsBrowser();
    // 按启动参数直达页面（--page=emoji/files/transfers/settings）
    const pg=window.__DEMO_PAGE__||"machines";
    if(pg==="chat"){showPage("chat")}
    else if(pg==="emoji"){
      showPage("chat");
      // toggleEmojiPanel 已在本 IIFE 开头定义（demo 分支之前），同步调用；
      // 此前 setTimeout(400) 方案实测回调不可靠（面板一直不出现），改直调。
      // 直接切到"QQ 经典"表情包 tab：epTab/epPack 是本 IIFE 闭包变量，
      // 不能用 qq.click() 模拟——重渲染会把 target 脱离 DOM 导致面板被误关
      epTab="pack";epPack=Object.keys(PACKS).includes("qq")?"qq":(Object.keys(PACKS)[0]||null);
      if(typeof toggleEmojiPanel==="function")toggleEmojiPanel();
    }
    else if(pg==="files"){
      state.fsTab="others";state.activeSharer=0;
      showPage("files");renderFileStation();renderSharerList();renderFsBrowser();
      document.querySelectorAll("#fsTabs button").forEach(b=>b.classList.toggle("active",b.dataset.ftab==="others"));
    }
    else if(pg==="transfers"){showPage("transfers")}
    else if(pg==="settings"){const nb=document.getElementById("navSettings");if(nb)nb.click()}
    return;
  }
  const T=window.__TAURI__;if(!T)return;
  const invoke=T.core.invoke,listen=T.event.listen,dlg=T.dialog;

  /* E2E 自动执行器：--e2e-steps + --e2e-autodispatch=<file> 注入（自动化集成测试用）。
     按时间线调用与用户点击完全相同的产品函数：自动分发→聊天→文件站→下载→传输页→分发进度→设置 */
  /* E2E 轨迹落盘：启动参数 --e2e-trace-file=<路径> 指定文件时，每条轨迹连同当前页面文字一起写进去。
     Windows 上测试脚本靠系统自动化读窗口文字；其它平台没有这个接口，就读这个文件 */
  window.__e2eFlush=function(hist){
    const f=window.__E2E_TRACE_FILE__;if(!f||!window.__TAURI__)return;
    try{
      window.__TAURI__.core.invoke("export_chat_text",{dest:f,content:hist.join("\n")+"\n<<<PAGE>>>\n"+(document.body.innerText||"").slice(0,12000)});
    }catch(e){}
  };
  /* 页面文字会随着步骤推进变化（例如分发状态稍后才变成「已送达」）：每半秒把最新页面文字再写一次。
     互动功能的执行器（extras.js）把完整轨迹留在 window.__ivAll，页面上的 div 只留最近几条 */
  if(window.__E2E_TRACE_FILE__){setInterval(()=>{try{
    /* 窗口被完全遮住时系统会挂起页面脚本（macOS）：把可见性变化记进轨迹，便于判断测试为什么停住 */
    const vis=document.visibilityState;
    if(window.__e2eVis!==vis){window.__e2eVis=vis;__e2eTrace("visibility:"+vis)}
    const el=document.getElementById("e2eTrace");
    const hist=window.__ivAll||(el?(el.textContent||"").split("\n"):[]);
    window.__e2eFlush(hist);
  }catch(e){}},500)}
  if(window.__E2E_STEPS__){
    /* E2E 执行器里程碑 trace：写入页面固定 div（UIA 可读，不会像 banner 一样自动消失） */
    window.__e2eTrace=function(s){
      try{
        let el=document.getElementById("e2eTrace");
        if(!el){el=document.createElement("div");el.id="e2eTrace";el.style.cssText="position:fixed;left:0;bottom:0;z-index:9999;font-size:10px;white-space:pre-wrap";document.body.appendChild(el)}
        /* 累积保留最近 40 条：失败详情不会被后续步骤覆盖，UIA 一次可读全量历史 */
        const hist=(el.textContent||"").split("\n").filter(Boolean).slice(-39);
        hist.push("E2E:"+s);
        el.textContent=hist.join("\n");
try{window.__e2eFlush(hist)}catch(e){}
      }catch(e){}
    };
    setTimeout(async()=>{
      try{
        __e2eTrace("exec-start");
        /* probe 等待放宽到 90s：同机双实例受 Windows 回环广播绑定顺序竞态影响，
           首次启动偶发互相不可见（测试脚本会重启 probe 自愈，这里只做长等待兜底） */
        let t=null;
        for(let i=0;i<90;i++){
          await refreshPeers();
          t=MACHINES.find(m=>m.name==="测试-悟空");
          if(t)break;
          if(i%15===0)__e2eTrace("waiting-"+i+"/machines="+MACHINES.length+"/names="+MACHINES.map(m=>m.name).join(",").slice(0,60));
          await new Promise(r=>setTimeout(r,1000));
        }
        if(!t){__e2eTrace("probe-NOT-found-90s");return}
        __e2eTrace("probe-found");
        renderMachines();
        renderMachines();
        /* 自动分发（若提供了文件）：共享 → 选目标 → AUTOPULL 逐台推送 */
        if(window.__E2E_DISPATCH__){
          await addDispatchPaths(window.__E2E_DISPATCH__.split("|").filter(Boolean));
          state.d.targets.add(t.id);
          renderWizard("d");
          startDispatch();
          for(let i=0;i<40;i++){
            const rows=state.d.dispatchRows||[];
            if(rows.length&&rows.every(r=>r.state==="ok"||r.state==="fail"||r.state==="queue"))break;
            await new Promise(r=>setTimeout(r,1000));
          }
        }
        /* 测试画布（paste/lightbox/群发图片共用） */
        const cv=document.createElement("canvas");cv.width=cv.height=160;
        const g=cv.getContext("2d");g.fillStyle="#4f7cff";g.fillRect(0,0,160,160);
        g.fillStyle="#fff";g.font="bold 24px sans-serif";g.fillText("E2E",58,88);
        /* chat：打开会话、填输入框、发送（与用户操作同路径） */
        openChatWith(t.id);
        await new Promise(r=>setTimeout(r,600));
        const input=$("#chatInput");if(input)input.value="hello-lanmate-e2e";
        sendChatMessage();
        __e2eTrace("chat-sent");
        await new Promise(r=>setTimeout(r,3000));
        /* paste-attach：msg 模式挂附件条（与 Ctrl+V 粘贴同一处理函数 attachPendingImg） */
        try{
          const blobP=await new Promise(r=>cv.toBlob(r,"image/png"));
          attachPendingImg(new File([blobP],"e2e-paste.png",{type:"image/png"}));
          __e2eTrace("at-paste");
        }catch(e){__e2eTrace("paste-ERR:"+String(e&&e.message||e).slice(0,60))}
        /* 附件条保持 6 秒：给 UIA 断言足够窗口（渲染进程忙时 UIA 会短暂只读到框架） */
        await new Promise(r=>setTimeout(r,6000));
        removePendingImg();
        /* drag-drop：与资源管理器拖放完全相同的处理函数（会话已选中） */
        if(window.__E2E_DROP__){
          await window.__handleDroppedFiles([window.__E2E_DROP__]);
          __e2eTrace("drop-handled");
          await new Promise(r=>setTimeout(r,3000));
        }
        /* emoji 面板：真函数直调（切到 QQ 经典包；epTab/epPack 为闭包变量） */
        try{
          epTab="pack";epPack=Object.keys(PACKS).includes("qq")?"qq":(Object.keys(PACKS)[0]||null);
          toggleEmojiPanel();
          __e2eTrace("at-emoji");
        }catch(e){__e2eTrace("emoji-ERR:"+String(e&&e.message||e).slice(0,60))}
        await new Promise(r=>setTimeout(r,6000));
        toggleEmojiPanel();
        await new Promise(r=>setTimeout(r,500));
        /* lightbox：图片放大模态（真实产品函数，画布已在上方创建） */
        openLightbox(cv.toDataURL(),"lightbox-e2e.png",null,null);
        await new Promise(r=>setTimeout(r,6000));
        closeLightbox();
        await new Promise(r=>setTimeout(r,500));
        /* file station：浏览他人共享树 */
        state.fsTab="others";
        showPage("files");
        await renderSharerList();
        const idx=sharerPeers.findIndex(x=>x.id===t.id);
        if(idx>=0){state.activeSharer=idx;renderSharerList();await renderFsBrowser();}
        __e2eTrace("at-fs");
        await new Promise(r=>setTimeout(r,4000));
        /* download：点下载卡片同路径 */
        startDownload(t.id,"probe-1.png","1.png");
        __e2eTrace("at-download");
        await new Promise(r=>setTimeout(r,4000));
        showPage("transfers");
        state.transferTab="done";renderTransfers();   /* 无头回归：直接渲染已完成页签 */
        __e2eTrace("at-transfers");
        await new Promise(r=>setTimeout(r,4000));
        /* 诊断：已完成记录必须带本地路径（"打开文件夹"依赖它） */
        try{
          const dn=TRANSFERS.done.find(x=>x.name==="1.png");
          __e2eTrace("v82-path:"+(dn?(dn.path||"<EMPTY>"):"<NO-REC>"));
        }catch(e){__e2eTrace("v82-path-ERR:"+String(e&&e.message||e).slice(0,50))}
        /* v0.13：收件箱必须登记这次下载（带本地路径），重启后仍可从记录打开 */
        try{
          await refreshInbox();
          const rec=INBOX.find(x=>/^1( \(\d+\))?\.png$/.test(x.name));
          __e2eTrace(rec&&rec.path?"inbox-ok":"inbox-FAIL:"+(rec?String(rec.path):"none"));
        }catch(e){__e2eTrace("inbox-ERR:"+String(e&&e.message||e).slice(0,50))}
        await new Promise(r=>setTimeout(r,1500));
        showPage("dispatch");
        __e2eTrace("at-dispatch");
        await new Promise(r=>setTimeout(r,4000));
        openModal("settingsModal");
        __e2eTrace("at-settings");
        await new Promise(r=>setTimeout(r,4000));
        /* ---- v0.18：节点身份认证（设置页里应有「只信任已验证的设备」开关） ---- */
        try{
          const sw18=document.querySelector('[data-bool="auth_strict"]');
          __e2eTrace(sw18?"v18-strict-switch-present":"v18-strict-switch-missing");
          /* 开关按 data-bool 绑定后应反映配置值（默认关闭） */
          await new Promise(r=>setTimeout(r,600));
          __e2eTrace(sw18&&!sw18.classList.contains("on")?"v18-strict-switch-off-by-default":"v18-strict-switch-default-FAIL");
        }catch(e){__e2eTrace("v18-switch-ERR:"+String(e&&e.message||e).slice(0,60))}
        closeModal("settingsModal");
        /* ---- v0.18：对端身份带公钥（签名已验证）；信任设备按公钥记录；严格模式不丢已验证的对端 ---- */
        try{
          const peers18=await invoke("get_peers");
          const p18=(peers18||[]).find(p=>p.user==="测试-悟空");
          __e2eTrace(p18&&p18.auth?"v18-peer-verified":"v18-peer-unverified:"+JSON.stringify(p18||null).slice(0,60));
          const pol18=await invoke("trusted_peer_set",{peerId:p18.id,trusted:true});
          __e2eTrace(pol18&&pol18.trusted_keys&&pol18.trusted_keys.length===1&&pol18.trusted_keys[0]===p18.auth?"v18-trust-key-ok":"v18-trust-key-FAIL:"+JSON.stringify(pol18).slice(0,80));
          if(typeof renderTrustedPeers==="function")renderTrustedPeers();
          await new Promise(r=>setTimeout(r,800));
          await invoke("bool_setting_set",{key:"auth_strict",value:true});
          const on18=await invoke("bool_setting_get",{key:"auth_strict"});
          __e2eTrace(on18===true?"v18-strict-on-ok":"v18-strict-on-FAIL:"+on18);
          await new Promise(r=>setTimeout(r,2500));
          const peers19=await invoke("get_peers");
          __e2eTrace((peers19||[]).some(p=>p.id===p18.id)?"v18-strict-keeps-verified":"v18-strict-dropped-verified");
          await invoke("bool_setting_set",{key:"auth_strict",value:false});
          const back18=await invoke("bool_setting_get",{key:"auth_strict"});
          __e2eTrace(back18===false?"v18-strict-off-ok":"v18-strict-off-FAIL:"+back18);
          const pol19=await invoke("trusted_peer_set",{peerId:p18.id,trusted:false});
          __e2eTrace(pol19&&pol19.trusted_keys.length===0&&pol19.trusted.length===0?"v18-untrust-ok":"v18-untrust-FAIL:"+JSON.stringify(pol19).slice(0,80));
          /* v0.18：设备备注（只存本机；机器列表显示备注并带出原名） */
          REMARKS=await invoke("peer_remark_set",{peerId:p18.id,peerKey:p18.auth,peerName:p18.user,name:"探针备注"});
          const rk19=REMARKS;
          await refreshPeers();const rm19=M(p18.id);
          __e2eTrace(rk19&&rk19[p18.id]&&rk19[p18.id].name==="探针备注"&&rm19&&rm19.name==="探针备注"&&rm19.realName===p18.user?"v18b-remark-ok"
            :"v18b-remark-FAIL:stored="+String(rk19&&rk19[p18.id]&&rk19[p18.id].key).slice(0,12)+" cur="+String(rm19&&rm19.auth).slice(0,12)+" inMap="+!!(REMARKS&&REMARKS[p18.id])+" name="+String(rm19&&rm19.name));
          /* 机器列表和详情卡上实际显示的样子（驱动脚本在这时截图） */
          closeModal("settingsModal");showPage("machines");state.selectedMachine=p18.id;renderMachines();
          __e2eTrace("v18b-remark-view");
          await new Promise(r=>setTimeout(r,3000));
          /* 公钥对不上的备注不显示（同一节点 ID 换了身份 = 另一台机器） */
          const keep19=REMARKS[p18.id];REMARKS[p18.id]={name:"探针备注",key:"0000",peer:p18.user};
          const fake19=remarkOf({id:p18.id,auth:p18.auth});REMARKS[p18.id]=keep19;
          __e2eTrace(fake19===""?"v18b-remark-keycheck-ok":"v18b-remark-keycheck-FAIL:"+fake19);
          REMARKS=await invoke("peer_remark_set",{peerId:p18.id,peerKey:p18.auth,peerName:p18.user,name:""});
          await refreshPeers();const rm19b=M(p18.id);
          __e2eTrace(!REMARKS[p18.id]&&rm19b&&rm19b.name===p18.user&&!rm19b.remark?"v18b-remark-clear-ok":"v18b-remark-clear-FAIL:"+JSON.stringify(rm19b).slice(0,80));
        }catch(e){__e2eTrace("v18-ERR:"+String(e&&e.message||e).slice(0,80))}
        await new Promise(r=>setTimeout(r,1500));
        /* ---- v0.11：软件部署页（真实渲染 + 在线设备进入目标列表） ---- */
        try{
          showPage("deploy");deployRenderTargets();
          __e2eTrace("at-deploy");
          await new Promise(r=>setTimeout(r,2500));
          const dt=document.getElementById("deployTargets");
          __e2eTrace(dt&&dt.innerText.indexOf("测试-悟空")>=0?"deploy-targets-ok":"deploy-targets-FAIL:"+String(dt&&dt.innerText).slice(0,40));
          showPage("machines");
        }catch(e){__e2eTrace("deploy-ERR:"+String(e&&e.message||e).slice(0,60))}
        await new Promise(r=>setTimeout(r,1500));
        /* ---- v0.4：状态签名持久化 ---- */
        try{
          await invoke("set_status",{status:"busy",signature:"E2E签名测试"});
          const si=await invoke("get_self_info");
          __e2eTrace(si&&si.signature==="E2E签名测试"?"v4-status-ok":"v4-status-FAIL");
        }catch(e){__e2eTrace("v4-status-ERR:"+String(e&&e.message||e).slice(0,60))}
        await new Promise(r=>setTimeout(r,800));
        /* ---- v0.4：快捷短语（保存 + 按真实发送路径发出一条） ---- */
        try{
          await invoke("set_quick_phrases",{list:["收到","E2E测试短语"]});
          openChatWith(t.id);
          await new Promise(r=>setTimeout(r,600));
          const inp2=$("#chatInput");if(inp2)inp2.value="E2E测试短语";
          sendChatMessage();
          __e2eTrace("v4-phrase-sent");
        }catch(e){__e2eTrace("v4-phrase-ERR:"+String(e&&e.message||e).slice(0,60))}
        await new Promise(r=>setTimeout(r,2500));
        /* ---- v0.4：公告广播（模态文本框 + 真实 sendNotice 路径，发给全部在线） ---- */
        try{
          const ta=document.getElementById("noticeText");if(ta)ta.value="E2E 公告广播测试";
          await window.sendNotice();
          __e2eTrace("v4-notice-sent");
        }catch(e){__e2eTrace("v4-notice-ERR:"+String(e&&e.message||e).slice(0,60))}
        await new Promise(r=>setTimeout(r,2000));
        /* ---- v0.4：群发图片（勾选 probe，复用 IMG 分片管线） ---- */
        try{
          state.chatTab="mass";
          state.massSelected.add(t.id);
          const blob2=await new Promise(r=>cv.toBlob(r,"image/png"));
          attachPendingImg(new File([blob2],"e2e-mass.png",{type:"image/png"}));
          sendChatMessage();
          __e2eTrace("v4-massimg-sent");
        }catch(e){__e2eTrace("v4-massimg-ERR:"+String(e&&e.message||e).slice(0,60))}
        await new Promise(r=>setTimeout(r,3500));
        state.chatTab="msg";state.massSelected.clear();removePendingImg();renderChat();
        /* ---- v0.4：聊天导出（仅显式注入路径时执行，避免无对话框环境挂起） ---- */
        if(window.__E2E_EXPORT__){
          try{
            await window.exportChat(window.__E2E_EXPORT__);
            __e2eTrace("v4-export-done");
          }catch(e){__e2eTrace("v4-export-ERR:"+String(e&&e.message||e).slice(0,60))}
          await new Promise(r=>setTimeout(r,800));
        }
        /* ---- v0.5：工具箱（ping / 端口探测 / 常用目录 / 网段扫描） ---- */
        try{
          showPage("tools");
          __e2eTrace("at-tools");
          const pr=await invoke("net_ping",{host:"127.0.0.1"});
          __e2eTrace(pr&&String(pr).toLowerCase().indexOf("ttl")>=0?"v5-ping-ok":"v5-ping-FAIL:"+String(pr).slice(0,40));
          await new Promise(r=>setTimeout(r,2000));
          /* 端口按本机实际生效的值（隔离联测时不是 43112） */
          const httpPort4e2e=(selfInfo&&selfInfo.http_port)||43112;
          const pc=await invoke("net_port_check",{host:"127.0.0.1",port:httpPort4e2e});
          __e2eTrace(pc?"v5-port-ok":"v5-port-FAIL");
          await new Promise(r=>setTimeout(r,2000));
                }catch(e){__e2eTrace("v5-tools-ERR:"+String(e&&e.message||e).slice(0,60))}
        await new Promise(r=>setTimeout(r,2000));
        try{
          const scan=await invoke("scan_subnet");
          const selfIp=selfInfo?selfInfo.addr:"";
          const hit=scan.find(h=>h.ip===selfIp&&h.lanmate);
          renderScanResults(scan);
          __e2eTrace(hit?"v5-scan-ok:n="+scan.length:"v5-scan-FAIL:self="+selfIp+"/n="+scan.length);
        }catch(e){__e2eTrace("v5-scan-ERR:"+String(e&&e.message||e).slice(0,60))}
        await new Promise(r=>setTimeout(r,2000));
        /* ---- v0.5：便签（增 → 渲染 → 删，全部走真实持久化） ---- */
        try{
          showPage("notes");
          await invoke("note_add",{text:"E2E便签测试"});
          const notes5=await invoke("note_list");
          renderNotes();
          __e2eTrace(notes5.some(n=>n.text==="E2E便签测试")?"at-notes":"v5-notes-FAIL");
          await new Promise(r=>setTimeout(r,2500));
          for(const n of notes5.filter(x=>x.text==="E2E便签测试"))await invoke("note_delete",{id:n.id});
          const left5=await invoke("note_list");
          renderNotes();
          __e2eTrace(left5.some(n=>n.text==="E2E便签测试")?"v5-notes-FAIL":"v5-notes-ok");
        }catch(e){__e2eTrace("v5-notes-ERR:"+String(e&&e.message||e).slice(0,60))}
        await new Promise(r=>setTimeout(r,2000));
        /* ---- v0.6：WoL / ARP / ping_once（真实命令调用） ---- */
        try{
          showPage("tools");state.toolsTab="wol";renderTools();
          await invoke("wol_send",{mac:"02:00:5E:00:00:E2"});
          __e2eTrace("at-v6-wol");
          await new Promise(r=>setTimeout(r,2000));
          const mac2=await invoke("wol_send",{mac:"02-00-5E-00-00-E2"});
          __e2eTrace(mac2===null?"v6-wol-ok":"v6-wol-FAIL");
          await new Promise(r=>setTimeout(r,2000));
          const arp=await invoke("arp_table");
          __e2eTrace(Array.isArray(arp)?"at-v6-arp:n="+arp.length:"v6-arp-FAIL");
          await new Promise(r=>setTimeout(r,2000));
          const rt=await invoke("ping_once",{host:"127.0.0.1"});
          __e2eTrace(rt!=null?"v6-ping-ok:"+rt+"ms":"v6-ping-FAIL");
        }catch(e){__e2eTrace("v6-ERR:"+String(e&&e.message||e).slice(0,60))}
        await new Promise(r=>setTimeout(r,2000));
        /* ---- v0.7：安装/自启（真实命令调用，安装产物保留在机器上，自启恢复原状） ---- */
        try{
          const st0=await invoke("get_install_state");
          __e2eTrace("at-v7-state:i="+st0.installed+",auto="+st0.autostart);
          await new Promise(r=>setTimeout(r,1500));
          /* macOS 只有以 .app 形式运行才能「安装到本机」；直接跑可执行文件（联测）时跳过安装，
             自启开关照常验证 */
          const ui4e2e=await invoke("self_update_info");
          const canInstall4e2e=ui4e2e.os!=="macos"||String(ui4e2e.exe_path||"").indexOf(".app/")>=0;
          if(canInstall4e2e){
            await invoke("install_app");
          const st1=await invoke("get_install_state");
            __e2eTrace(st1.installed?(st1.desktop_shortcut&&st1.startmenu_shortcut?"v7-install-ok":"v7-install-ok:noshortcut"):"v7-install-FAIL:"+JSON.stringify(st1));
          }else{
            __e2eTrace("v7-install-skip:not-bundled");
          }
          await new Promise(r=>setTimeout(r,1500));
          await invoke("set_autostart",{enable:true});
          const st2=await invoke("get_install_state");
          __e2eTrace(st2.autostart?"v7-autostart-ok":"v7-autostart-FAIL");
          await new Promise(r=>setTimeout(r,1500));
          await invoke("set_autostart",{enable:!!st0.autostart});
          const st3=await invoke("get_install_state");
          __e2eTrace(st3.autostart===!!st0.autostart?"v7-restore-ok":"v7-restore-FAIL");
        }catch(e){__e2eTrace("v7-ERR:"+String(e&&e.message||e).slice(0,60))}
        await new Promise(r=>setTimeout(r,2000));
        /* ---- v0.7.1：短语按钮真实接线（按钮 .click() 与用户点击同路径 → 菜单渲染非空且展开） ---- */
        try{
          closeDropdowns();
          const qw=document.getElementById("quickMenuWrap");
          const qb=qw?qw.querySelector("button"):null;
          if(qb)qb.click();
          await new Promise(r=>setTimeout(r,500));
          const qm=document.getElementById("quickMenu");
          const opened=qw&&qw.classList.contains("open");
          const hasItems=qm&&qm.innerHTML.indexOf("收到")>=0;
          __e2eTrace(opened&&hasItems?"v71-phrase-menu-ok":"v71-phrase-menu-ERR:open="+opened+"/items="+hasItems);
          closeDropdowns();
        }catch(e){__e2eTrace("v71-phrase-ERR:"+String(e&&e.message||e).slice(0,60))}
        await new Promise(r=>setTimeout(r,1500));
        /* ---- v0.7.1：文件图片升级渲染（type:"file" + .png 扩展名 → 图片气泡） ---- */
        try{
          openChatWith(t.id);
          await new Promise(r=>setTimeout(r,400));
          const sess=SESSIONS.find(x=>x.peer===t.id)||{peer:t.id,mass:false};
          const h71=window.bubbleHTML({from:"me",type:"file",time:"12:00",
            file:{name:"截图 2026-12-01 174851.png",size:"12 KB",fid:"f-e2e71",dir:"out",state:"shared",peerId:t.id}},sess,0);
          __e2eTrace(h71.indexOf("img-msg")>=0?"v71-imgfile-ok":"v71-imgfile-ERR:no-img-msg");
        }catch(e){__e2eTrace("v71-imgfile-ERR:"+String(e&&e.message||e).slice(0,60))}
        await new Promise(r=>setTimeout(r,1500));
        /* 收尾切回聊天页：保持与 v0.4 相同的最终可见状态（回归断言依赖聊天预览可见） */
        openChatWith(t.id);
        await new Promise(r=>setTimeout(r,800));
        window.__E2E_DONE__=true;
        __e2eTrace("done");
      }catch(e){__e2eTrace("ERR:"+(e&&e.message||e).slice(0,80))}
    },3000);
  }

  /* 清空演示数据 */
  MACHINES.length=0;SESSIONS.length=0;SHARERS.length=0;
  TRANSFERS.active.length=0;TRANSFERS.done.length=0;TRANSFERS.failed.length=0;
  state.selectedMachine=null;state.activeSession=null;state.activeSharer=0;
  state.foundNew.length=0;state.checked.clear();
  GROUPS.length=0;GROUPS.push("局域网");

  const fmtSize=b=>b>=1073741824?(b/1073741824).toFixed(1)+" GB":b>=1048576?(b/1048576).toFixed(1)+" MB":b>=1024?(b/1024).toFixed(1)+" KB":b+" B";
  const fmtEta=s=>s>=3600?"剩余 "+Math.round(s/3600)+"h":s>=60?"剩余 "+Math.round(s/60)+"m":"剩余 "+Math.max(1,Math.round(s))+"s";

  let selfInfo=null,recvDir="";
  try{selfInfo=await invoke("get_self_info")}catch(e){}
  try{recvDir=await invoke("recv_dir")}catch(e){}
  /* 设置页“默认保存目录”输入框回填当前值（之前一直空白，用户不知道文件存哪） */
  {const rd=document.getElementById("setRecvDirInput");if(rd)rd.value=recvDir;}

  /* ---- 0. 自绘标题栏：窗口按钮 ---- */
  try{
    const win=T.window.getCurrentWindow();
    const on=(id,fn)=>{const b=document.getElementById(id);if(b)b.addEventListener("click",fn)};
    on("btnWinMin",()=>win.minimize());
    on("btnWinMax",()=>win.toggleMaximize());
    on("btnWinClose",()=>win.close());
  }catch(e){console.error("window controls",e)}

  /* ---- 机器详情：对方电脑公开的共享文件夹（Windows 的 net view；点击即可打开） ---- */

  const SMB_CACHE={};   // 机器 id -> {loading, shares, error}

  {

    const base=window.renderMachineDetail;

    window.renderMachineDetail=function(){

      base();

      const box=document.getElementById("machineDetail");

      const m=state.selectedMachine?M(state.selectedMachine):null;

      if(!box||!m)return;

      let host=document.getElementById("smbSection");

      if(!host){

        host=document.createElement("div");

        host.id="smbSection";

        host.style.cssText="margin-top:14px;padding-top:12px;border-top:1px solid var(--border-default)";

        box.appendChild(host);

      }

      const c=SMB_CACHE[m.id]||{loading:false,shares:null,error:""};

      let inner='<div style="font-size:12px;font-weight:600;color:var(--text-secondary);margin-bottom:8px;display:flex;align-items:center;gap:8px">共享文件夹'

        +'<button class="btn btn-text btn-sm" style="margin-left:auto" onclick="loadSmbShares(\''+esc(m.id)+'\')">'+((c.shares||c.error)?"刷新":"查看")+'</button></div>';

      if(c.loading)inner+='<div style="font-size:12px;color:var(--text-tertiary)">正在读取…</div>';

      else if(c.error)inner+='<div style="font-size:12px;color:var(--text-tertiary)">'+esc(c.error)+'</div>';

      else if(c.shares)inner+=c.shares.length

        ?c.shares.map(x=>'<div style="display:flex;align-items:center;gap:8px;padding:5px 0;font-size:13px"><span style="flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap" title="'+esc(x.comment||"")+'">📁 '+esc(x.name)+(x.comment?' <span style="opacity:.55;font-size:12px">'+esc(x.comment)+'</span>':"")+'</span><button class="btn btn-text btn-sm" onclick="openSmbShare(\''+esc(m.ip)+'\',\''+esc(x.name)+'\')">打开</button></div>').join("")

        :'<div style="font-size:12px;color:var(--text-tertiary)">对方没有公开的共享文件夹</div>';

      host.innerHTML=inner;

    };

    window.loadSmbShares=async function(id){

      const m=M(id);if(!m)return;

      SMB_CACHE[id]={loading:true,shares:null,error:""};

      renderMachineDetail();

      try{SMB_CACHE[id]={loading:false,shares:await invoke("net_smb_shares",{host:m.ip}),error:""}}

      catch(e){SMB_CACHE[id]={loading:false,shares:null,error:String(e&&e.message||e)}}

      if(state.selectedMachine===id)renderMachineDetail();

    };

    window.openSmbShare=function(ip,name){invoke("open_path",{path:"\\\\"+ip+"\\"+name}).catch(e=>showToast("打开失败："+e))};

  }



  /* ---- 1. 在线对端（2s 轮询） ---- */
  /* 接收策略：confirm=true 时对方分发的文件需手动确认（信任的设备 trusted 除外）。
     声明在前、稍后再从后端读取，避免启动初期收到消息时变量还未初始化 */
  let recvPolicy={confirm:false,trusted:[],trusted_keys:[]};
  /* 信任设备按节点公钥判定（c.auth 是接收方校验通过的发送方公钥；旧版本对端没有）。
     节点 ID 可以伪造，公钥对应的私钥造不出来，所以不再按 c.from 判断 */
  window.isTrustedPeer=function(c){return !!(c&&c.auth&&(recvPolicy.trusted_keys||[]).indexOf(c.auth)>=0)};
  /* 设备备注：我给别的设备起的名字。只存本机（不发给对方），按节点 ID 记，连同设置时对方的公钥。
   p.auth（对方当前公钥）和记录的不一致 = 同一个 ID 换了身份，备注作废。
   备注只是显示用的名字，和「信任的设备」「已验证」没有关系 */
  let REMARKS={};
  function remarkOf(p){const r=REMARKS[p.id];return r&&String(r.key||"")===String(p.auth||"")?r.name:""}
  /* 对方公钥变了的备注：从配置里删掉并提示一次 */
  function dropStaleRemarks(peers){
    const stale=peers.filter(p=>{const r=REMARKS[p.id];return r&&String(r.key||"")!==String(p.auth||"")});
    if(!stale.length)return;
    const names=stale.map(p=>REMARKS[p.id].name);
    stale.forEach(p=>delete REMARKS[p.id]);
    stale.forEach(p=>invoke("peer_remark_set",{peerId:p.id,peerKey:p.auth||null,peerName:p.user,name:""}).catch(()=>{}));
    renderRemarkList();
    showToast("设备身份已变化，已清除备注："+names.join("、"));
  }
  function renderRemarkList(){
    const box=document.getElementById("peerRemarks");if(!box)return;
    const chips=Object.keys(REMARKS).map(id=>{
      const r=REMARKS[id],m=M(id),origin=m?m.realName:r.peer;
      return '<span style="display:inline-flex;align-items:center;gap:6px;padding:2px 10px;border:1px solid var(--border-strong);border-radius:999px;font-size:12px;max-width:100%">'
        +esc(r.name)+(origin?'<span style="opacity:.55">'+esc(origin)+'</span>':"")
        +'<a href="javascript:void(0)" style="opacity:.55" title="清除备注" onclick="clearPeerRemark(\''+esc(id)+'\')">✕</a></span>';
    });
    box.innerHTML=chips.length?chips.join(""):'<span style="font-size:12px;color:var(--text-tertiary)">暂无。在机器列表或聊天窗口点 ✎ 给设备起个名字</span>';
  }
  window.editPeerRemark=function(id){
    const m=M(id);if(!m)return;
    let mask=document.getElementById("remarkModal");
    if(!mask){
      mask=document.createElement("div");mask.className="modal-mask";mask.id="remarkModal";
      mask.innerHTML='<div class="modal" style="width:400px;height:auto">'
        +'<div class="modal-head">✎ 设置备注<button class="icon-btn" style="margin-left:auto" onclick="closeModal(\'remarkModal\')"><svg class="ic ic-s"><use href="#ic-x"/></svg></button></div>'
        +'<div style="padding:16px 20px;display:flex;flex-direction:column;gap:10px">'
        +'<div style="font-size:12px;color:var(--text-tertiary)">只在自己这台电脑上显示，对方看不到；留空即清除备注</div>'
        +'<input class="select" id="remarkInput" maxlength="20" placeholder="例如：老王的电脑" onkeydown="if(event.key===\'Enter\')savePeerRemark()">'
        +'<div style="display:flex;gap:8px;justify-content:flex-end"><button class="btn btn-secondary btn-sm" onclick="closeModal(\'remarkModal\')">取消</button><button class="btn btn-primary btn-sm" onclick="savePeerRemark()">保存</button></div>'
        +'</div></div>';
      document.body.appendChild(mask);
    }
    mask.dataset.peer=id;
    const inp=document.getElementById("remarkInput");inp.value=m.remark||"";
    openModal("remarkModal");inp.focus();inp.select();
  };
  window.savePeerRemark=async function(){
    const id=document.getElementById("remarkModal").dataset.peer,m=M(id);if(!m)return;
    const name=document.getElementById("remarkInput").value;
    try{
      REMARKS=await invoke("peer_remark_set",{peerId:id,peerKey:m.auth||null,peerName:m.realName||m.name,name});
      await refreshPeers();renderRemarkList();closeModal("remarkModal");
      showToast(name.trim()?"已保存备注":"已清除备注");
    }catch(e){showToast("保存失败："+String(e&&e.message||e))}
  };
  window.clearPeerRemark=async function(id){
    try{REMARKS=await invoke("peer_remark_set",{peerId:id,peerKey:null,peerName:"",name:""});await refreshPeers();renderRemarkList()}catch(e){showToast("操作失败："+e)}
  };
  /* 发现包里的 os 是 "windows" / "macos" / "linux"，转成展示名 */
  function osLabel(os){
    const o=String(os||"").toLowerCase();
    return o==="macos"?"macOS":o==="windows"?"Windows":o==="linux"?"Linux":(os||"—");
  }
  async function refreshPeers(){
    try{
      const peers=await invoke("get_peers");
      dropStaleRemarks(peers);
      MACHINES.length=0;
      peers.forEach(p=>{const remark=remarkOf(p);return MACHINES.push({id:p.id,name:remark||p.user,realName:p.user,remark,auth:p.auth||null,host:p.device,ip:p.addr,
        group:"局域网",online:true,
        os:osLabel(p.os),
        version:p.version||"—",mem:"—",disk:"—",
        status:p.status||"online",sig:p.signature||"",httpPort:p.http_port||43112,
        allowDeploy:false,share:true,unread:0})});
      for(let i=SESSIONS.length-1;i>=0;i--){
        const s=SESSIONS[i];
        if(!s.mass&&!MACHINES.some(m=>m.id===s.peer))SESSIONS.splice(i,1);
      }
      if(state.activeSession&&!SESSIONS.some(s=>s.id===state.activeSession))
        state.activeSession=SESSIONS[0]?SESSIONS[0].id:null;
      renderMachines();renderChat();updateStatusbar();
      fillBrowserUrl();
      if(state.page==="deploy")deployRenderTargets();
      if(state.page==="files")renderFileStation();
      try{lanUpdateNotify()}catch(e){}
      if(state.page==="assets")renderAssets();
    }catch(e){console.error("refreshPeers",e)}
  }
  try{REMARKS=await invoke("peer_remark_list")||{}}catch(e){REMARKS=REMARKS||{}}
  await refreshPeers();
  setInterval(refreshPeers,2000);
  try{listen("peers-changed",()=>{refreshPeers()})}catch(e){}

  /* ---- 网卡选择：多网卡（有线 / Wi-Fi / VPN）时指定对外广播和显示的本机地址 ---- */
  function updateSelfIp(){
    invoke("get_self_info").then(p=>{
      const el=document.getElementById("stSelfIp");
      if(el&&p&&p.addr&&p.addr!=="0.0.0.0")el.textContent=p.addr;
    }).catch(()=>{});
  }
  async function loadNicSelect(){
    const sel=document.getElementById("nicSel");if(!sel)return;
    try{
      const list=await invoke("list_net_interfaces");
      const cur=await invoke("get_bind_ip");
      const opts='<option value="">自动（默认网卡）</option>'+list.map(n=>'<option value="'+esc(n.ip)+'"'+(n.ip===cur?" selected":"")+'>'+esc(n.name+" · "+n.ip)+'</option>').join("");
      if(sel.dataset.sig!==opts){sel.innerHTML=opts;sel.dataset.sig=opts}
    }catch(e){}
  }
  window.pickNetInterface=function(ip){
    invoke("set_bind_ip",{ip}).then(()=>{
      showToast(ip?("已切换到网卡 "+ip+"，对方将看到这个地址"):"已恢复自动选择网卡");
      loadNicSelect();updateSelfIp();
    }).catch(e=>showToast("切换网卡失败："+e));
  };
  updateSelfIp();loadNicSelect();
  setInterval(updateSelfIp,3000);
  setInterval(loadNicSelect,10000);

  /* ---- 2. 聊天 ---- */
  function ensureSession(pid){
    let s=SESSIONS.find(x=>x.peer===pid);
    if(!s){s={id:"p"+pid,peer:pid,unread:0,pinned:false,messages:[]};SESSIONS.push(s);loadHistoryInto(s)}
    return s;
  }
  /* 历史时间戳 → HH:MM */
  function fmtTs(ts){try{const d=new Date(ts);return String(d.getHours()).padStart(2,"0")+":"+String(d.getMinutes()).padStart(2,"0")}catch(e){return nowTime()}}
  /* 聊天历史持久化：会话首次创建时从 SQLite 载入最近 200 条，用与实时消息一致的解析重建卡片 */
  function loadHistoryInto(s){
    if(s.historyLoaded||s.mass)return;
    s.historyLoaded=true;
    invoke("load_history",{peerId:s.peer,limit:200}).then(recs=>{
      if(!recs||!recs.length)return;
      const parsed=recs.map(r=>{
        const from=r.from==="me"?"me":"peer";
        const t=r.text||"";
        const pull=t.match(/^AUTOPULL\|([^|]+)\|([^|]+)\|(\d+)$/);
        if(pull)return{from,type:"file",time:fmtTs(r.ts),
          file:{name:pull[2],size:fmtSize(+pull[3]),fid:pull[1],dir:from==="me"?"out":"in",state:"shared",peerId:s.peer}};
        if(t==="NUDGE|")return{from,type:"sys",time:fmtTs(r.ts),
          text:from==="me"?"你向对方发送了一个抖动":((M(s.peer)||{}).name||"对方")+" 向你发送了一个抖动"};
        const voice=t.match(/^VOICE\|([^|]+)\|([^|]+)\|(\d+)\|(\d+)$/);
        if(voice)return{from,type:"voice",time:fmtTs(r.ts),
          file:{name:voice[2],size:fmtSize(+voice[3]),fid:voice[1],dir:from==="me"?"out":"in",state:"shared",peerId:s.peer,ms:+voice[4]}};
        const share=parseNotify(t);
        if(share)return{from,type:share.img?"image":"file",time:fmtTs(r.ts),
          file:Object.assign(share,{dir:from==="me"?"out":"in",state:"shared",peerId:s.peer})};
        return{from,type:"text",text:t,time:fmtTs(r.ts)};
      });
      /* 去重：竞态下 live 消息可能已入列（pump 先落库再 emit） */
      const exist=new Set(s.messages.map(m=>m.from+"|"+((m.file&&(m.file.fid||m.file.name))||m.text||"")+"|"+m.time));
      const add=parsed.filter(m=>!exist.has(m.from+"|"+((m.file&&(m.file.fid||m.file.name))||m.text||"")+"|"+m.time));
      if(!add.length)return;
      s.messages=add.concat(s.messages);
      if(state.activeSession===s.id&&state.page==="chat"&&state.chatTab==="msg")renderChatRight();else renderChat();
    }).catch(()=>{});
  }
  /* 机器卡片“发消息”（openChatWith，原型函数）创建的会话同样要加载历史 */
  const _openChatWith=window.openChatWith;
  window.openChatWith=function(mid){
    _openChatWith(mid);
    const s=SESSIONS.find(x=>x.peer===mid);
    if(s)loadHistoryInto(s);
  };
  /* 文件站直链（预览/下载共用）：本机用 127.0.0.1，对端用其广播地址 */
  function stationURL(peerId,fid){
    const ip=peerId?((M(peerId)||{}).ip||""):"127.0.0.1";
    const port=(M(peerId)||{}).httpPort||43112;
    return "http://"+ip+":"+port+"/file/"+encodeURIComponent(fid);
  }
  /* 共享通知文本 → 消息数据。新协议 FILE|fid|name|sizeBytes 与 IMG|...；兼容旧版「我共享了文件…」 */
  function parseNotify(t){    let m=t.match(/^(FILE|IMG)\|([^|]+)\|([^|]+)\|(\d+)$/);
    if(m)return{img:m[1]==="IMG",fid:m[2],name:m[3],size:fmtSize(+m[4])};
    m=t.match(/^我共享了文件「(.+?)」\((.+?)\)，/);
    return m?{img:false,name:m[1],size:m[2]}:null;
  }
  window.sendChatMessage=function(){
    const input=$("#chatInput");const text=input.value.trim();
    const img=pendingImg;
    if(!text&&!img)return;
    if(state.chatTab==="mass"){
      const ids=[...state.massSelected];
      if(!ids.length){showToast("请先在左侧勾选收件人");return}
      if(img){
        input.value="";pendingImg=null;renderImgAttach();
        massImageSend(img.file,img.name,ids);
        return;
      }
      input.value="";
      let mass=SESSIONS.find(s=>s.mass);
      if(!mass){mass={id:"__mass__",peer:"__mass__",unread:0,pinned:false,mass:true,messages:[]};SESSIONS.push(mass)}
      mass.messages.push({from:"me",type:"mass",text,time:nowTime(),massCount:ids.length});
      renderChatRight();
      showBanner("群发已提交","正在发送给 "+ids.length+" 台在线机器","success",()=>showPage("chat"));
      /* 逐台送达状态：全部发完后在群发记录里汇总（成功几台、哪几台失败及原因） */
      (async()=>{
        const results=await Promise.all(ids.map(async id=>{
          const name=(M(id)||{name:id}).name;
          try{
            const r=await invoke("send_chat",{peerId:id,text});
            return {name,ok:!!r.ok,error:r.ok?"":(r.error||"未知原因")};
          }catch(e){return {name,ok:false,error:String(e&&e.message||e)}}
        }));
        const ok=results.filter(r=>r.ok),bad=results.filter(r=>!r.ok);
        let summary="已送达 "+ok.length+" 台";
        if(bad.length)summary+="；未送达 "+bad.length+" 台："+bad.map(r=>r.name+"（"+r.error+"）").join("、");
        mass.messages.push({from:"sys",type:"sys",text:summary,time:nowTime()});
        if(state.activeSession===mass.id&&state.page==="chat")renderChatRight();
        if(bad.length)showToast(summary);else showBanner("群发完成",summary,"success",()=>openChatMass(ids));
      })();
      return;
    }
    const s=activeSessionObj();if(!s)return;
    input.value="";
    pendingImg=null;renderImgAttach();
    if(text){
      s.messages.push({from:"me",type:"text",text,time:nowTime()});
      renderChatRight();
      invoke("send_chat",{peerId:s.peer,text}).then(r=>{
        if(!r.ok){
          s.messages.push({from:"sys",type:"sys",text:"发送失败："+(r.error||"未知原因"),time:nowTime()});
          if(state.activeSession===s.id&&state.page==="chat")renderChatRight();
        }
      }).catch(e=>{
        s.messages.push({from:"sys",type:"sys",text:"发送失败："+e,time:nowTime()});
        if(state.page==="chat")renderChatRight();
      });
    }
    if(img)pasteImageSend(img.file,img.name);   // 图片随文本一起发出（IMG| 协议独立消息，紧随文本）
  };
  listen("chat-inbound",ev=>{
    const c=ev.payload;
    const s=ensureSession(c.from);
    /* 批量分发协议 AUTOPULL|fid|name|sizeBytes：消息卡片 + 自动下载到接收目录。
       接收策略设为「需确认」且对方不是信任设备时，只出文件卡片、不自动下载，由用户点击接收 */
    const pull=c.text.match(/^AUTOPULL\|([^|]+)\|([^|]+)\|(\d+)$/);
    if(pull){
      /* 「不接收文件」：不下载，在会话里留一条记录，并告诉对方 */
      if(recvPolicy.block){
        s.messages.push({from:"sys",type:"sys",text:"已拒收「"+pull[2]+"」（已开启不接收文件）",time:nowTime()});
        invoke("send_chat",{peerId:c.from,text:"「"+pull[2]+"」没有被接收：对方开启了「不接收文件」。需要接收时，请让对方在 设置 → 接收策略 里关闭。"}).catch(()=>{});
        showToast("已拒收 "+(c.from_name||"对方")+" 发来的「"+pull[2]+"」");
        return;
      }
      const needConfirm=!!recvPolicy.confirm&&!isTrustedPeer(c);
      s.messages.push({from:"peer",type:"file",time:nowTime(),
        file:{name:pull[2],size:fmtSize(+pull[3]),fid:pull[1],dir:"in",state:"shared",peerId:c.from,auto:true,pending:needConfirm}});
      if(needConfirm){
        s.unread=(s.unread||0)+1;updateStatusbar();
        showBanner((c.from_name||"对方")+" 发来文件","「"+pull[2]+"」等待你接收，点击前往聊天","warn",()=>openChatWith(c.from));
        if(state.page==="chat")renderChat();
        return;
      }
      if(state.activeSession===s.id&&state.page==="chat"&&state.chatTab==="msg"){
        renderChatRight();
      }else{
        s.unread=(s.unread||0)+1;updateStatusbar();
        showBanner("批量分发","正在自动接收 "+(c.from_name||"对方")+" 的「"+pull[2]+"」","success",()=>openChatWith(c.from));
        if(state.page==="chat")renderChat();
      }
      setTimeout(()=>startDownload(c.from,pull[1],pull[2],true),300);
      return;
    }
    /* 抖一抖：记一行系统消息，窗口抖动并响铃 */
    if(c.text==="NUDGE|"){
      s.messages.push({from:"peer",type:"sys",text:(c.from_name||"对方")+" 向你发送了一个抖动",time:nowTime()});
      if(state.activeSession===s.id&&state.page==="chat"&&state.chatTab==="msg"){renderChatRight()}
      else{
        s.unread=(s.unread||0)+1;updateStatusbar();
        showBanner((c.from_name||"对方")+" 向你发送了一个抖动","点击查看聊天","brand",()=>openChatWith(c.from));
        if(state.page==="chat")renderChat();
      }
      nudgeShake();
      return;
    }
    const voice=c.text.match(/^VOICE\|([^|]+)\|([^|]+)\|(\d+)\|(\d+)$/);
    if(voice){
      s.messages.push({from:"peer",type:"voice",time:nowTime(),
        file:{name:voice[2],size:fmtSize(+voice[3]),fid:voice[1],dir:"in",state:"shared",peerId:c.from,ms:+voice[4]}});
      if(state.activeSession===s.id&&state.page==="chat"&&state.chatTab==="msg"){renderChatRight()}
      else{
        s.unread=(s.unread||0)+1;updateStatusbar();
        showBanner((c.from_name||"对方")+" 发来一段语音",fmtDur(+voice[4])+" · 点击播放","success",()=>openChatWith(c.from));
        if(state.page==="chat")renderChat();
      }
      return;
    }
    const share=parseNotify(c.text);
    let autoFile=false;
    if(share){
      /* 文件消息与批量分发同一套接收策略：不接收则拒收；需确认且非信任设备只出卡片；否则自动接收 */
      const isFile=!share.img;
      if(isFile&&recvPolicy.block){
        s.messages.push({from:"sys",type:"sys",text:"已拒收「"+share.name+"」（已开启不接收文件）",time:nowTime()});
        invoke("send_chat",{peerId:c.from,text:"「"+share.name+"」没有被接收：对方开启了「不接收文件」。需要接收时，请让对方在 设置 → 接收策略 里关闭。"}).catch(()=>{});
        showToast("已拒收 "+(c.from_name||"对方")+" 发来的「"+share.name+"」");
        return;
      }
      const needConfirm=isFile&&!!recvPolicy.confirm&&!isTrustedPeer(c);
      s.messages.push({from:"peer",type:share.img?"image":"file",time:nowTime(),
        file:Object.assign(share,{dir:"in",state:"shared",peerId:c.from,pending:needConfirm})});
      if(needConfirm){
        s.unread=(s.unread||0)+1;updateStatusbar();
        showBanner((c.from_name||"对方")+" 发来文件","「"+share.name+"」等待你接收，点击前往聊天","warn",()=>openChatWith(c.from));
        if(state.page==="chat")renderChat();
        return;
      }
      if(isFile){
        /* 普通文件：与 AUTOPULL 一致，收到即自动下载到接收目录 */
        autoFile=true;
        setTimeout(()=>startDownload(c.from,share.fid,share.name,true),300);
      }
    }else{
      s.messages.push({from:"peer",type:"text",text:c.text,time:nowTime()});
    }
    if(state.activeSession===s.id&&state.page==="chat"&&state.chatTab==="msg"){
      renderChatRight();
    }else{
      s.unread=(s.unread||0)+1;updateStatusbar();
      showBanner(c.from_name+" 发来一条消息",share?(autoFile?"正在自动接收文件「"+share.name+"」":share.img?"发来一张图片":"共享了文件「"+share.name+"」"):c.text,"success",()=>openChatWith(c.from));
      if(state.page==="chat")renderChat();
    }
  });

  /* ---- 2.6 公告广播：收（置顶横幅）与发（全在线机器） ---- */
  const NOTICES=[];
  window.renderNoticeBar=function(){
    const bar=document.getElementById("noticeBar");if(!bar)return;
    const n=NOTICES.find(x=>!x.read);
    const unread=NOTICES.filter(x=>!x.read).length;
    const style="margin-bottom:12px;padding:8px 14px;background:var(--brand-100);border:1px solid var(--brand-500);border-radius:10px;font-size:13px;display:flex;align-items:center;gap:8px";
    if(!n){
      bar.style.display=NOTICES.length?"":"none";
      bar.innerHTML=NOTICES.length
        ?'<div style="'+style+'">📢 <span style="opacity:.7">公告已全部读过</span><button class="btn btn-text btn-sm" style="margin-left:auto" onclick="openNoticeCenter()">全部公告（'+NOTICES.length+'）</button></div>'
        :"";
      return;
    }
    bar.style.display="";
    bar.innerHTML='<div style="'+style+'">📢 <b>'+esc(n.from_name)+'</b> 发布公告：'+esc(n.text)
      +' <span style="opacity:.55;font-size:12px">'+esc(n.time||"")+'</span>'
      +'<button class="btn btn-text btn-sm" style="margin-left:auto" onclick="openNoticeCenter()">全部公告（'+NOTICES.length+(unread>1?"，未读 "+unread:"")+'）</button>'
      +'<button class="btn btn-text btn-sm" onclick="dismissNotice()">关闭</button></div>';
  };
  /* 关闭横幅 = 把当前这条标为已读；下一条未读的公告接着显示 */
  window.dismissNotice=function(){
    const n=NOTICES.find(x=>!x.read);if(n)n.read=true;
    renderNoticeBar();
  };
  window.openNoticeCenter=function(){
    NOTICES.forEach(n=>n.read=true);
    renderNoticeBar();
    const body=document.getElementById("noticeCenterBody");
    if(body){
      body.innerHTML=NOTICES.length
        ?NOTICES.map(n=>'<div style="padding:10px 0;border-top:1px solid var(--border-default)"><div style="font-size:12px;color:var(--text-tertiary)">'+esc(n.from_name)+' · '+esc(n.time||"")+'</div><div style="margin-top:2px;white-space:pre-wrap">'+esc(n.text)+'</div></div>').join("")
        :'<div class="empty-state">还没有收到过公告</div>';
    }
    openModal("noticeCenterModal");
  };
  window.clearNotices=function(){NOTICES.length=0;renderNoticeBar();closeModal("noticeCenterModal");showToast("已清空公告")};
  listen("notice-inbound",ev=>{
    const n=ev.payload||{};
    NOTICES.unshift({from_name:n.from_name||"对方",text:n.text||"",time:nowTime(),read:false});
    if(NOTICES.length>50)NOTICES.length=50;
    renderNoticeBar();
    showBanner((n.from_name||"对方")+" 发布了公告",(n.text||"").slice(0,60),"brand",()=>window.openNoticeCenter());
  });
  window.openNoticeModal=function(){
    openModal("noticeModal");
    const ta=document.getElementById("noticeText");if(ta)ta.value="";
  };
  window.sendNotice=async function(){
    const ta=document.getElementById("noticeText");
    const text=((ta&&ta.value)||"").trim();
    if(!text){showToast("公告内容不能为空");return}
    const ids=MACHINES.filter(m=>m.online).map(m=>m.id);
    if(!ids.length){showToast("当前没有在线机器，公告未发送");return}
    closeModal("noticeModal");
    if(ta)ta.value="";
    let ok=0;
    for(const id of ids){await new Promise(r=>setTimeout(r,80));
      const r=await invoke("send_notice",{peerId:id,text}).catch(()=>null);
      if(r&&r.ok)ok++;
    }
    showToast("公告已发送给 "+ok+" / "+ids.length+" 台在线机器");
  };

  /* ---- 2.7 快捷短语（配置持久化，输入区下拉插入） ---- */
  window.__QUICK_PHRASES__=[];
  try{window.__QUICK_PHRASES__=await invoke("get_quick_phrases")}catch(e){}
  if(!window.__QUICK_PHRASES__||!window.__QUICK_PHRASES__.length){
    /* 首次使用给默认短语（收到/好的/稍等），并写回配置 */
    window.__QUICK_PHRASES__=["收到","好的","稍等"];
    invoke("set_quick_phrases",{list:window.__QUICK_PHRASES__}).catch(()=>{});
  }
  function renderQuickMenu(){
    const menu=$("#quickMenu");if(!menu)return;
    menu.innerHTML=window.__QUICK_PHRASES__.map(p=>
      '<button style="text-align:left;padding:6px 10px;font-size:13px" onclick="insertQuickPhrase(this.dataset.p)" data-p="'+esc(p)+'">'+esc(p)+'</button>'
    ).join("")
    +'<div style="height:1px;background:var(--border-default);margin:4px 0"></div>'
    +'<button style="text-align:left;padding:6px 10px;font-size:12px;color:var(--text-secondary)" onclick="openQuickModal()">⚙ 管理短语…</button>';
  }
  window.toggleQuickMenu=function(ev){renderQuickMenu();toggleDropdown(ev,'quickMenuWrap')};
  window.insertQuickPhrase=function(t){
    const input=$("#chatInput");
    if(input){const pos=input.selectionStart||input.value.length;input.setRangeText(t,pos,pos,"end");input.focus()}
    closeDropdowns();
  };
  window.openQuickModal=function(){closeDropdowns();renderQuickModal();openModal("quickModal")};
  window.renderQuickModal=function(){
    const box=document.getElementById("qmList");if(!box)return;
    box.innerHTML=window.__QUICK_PHRASES__.length?window.__QUICK_PHRASES__.map(p=>
      '<div style="display:flex;align-items:center;gap:8px;border:1px solid var(--border-default);border-radius:8px;padding:5px 10px">'
      +'<span style="flex:1">'+esc(p)+'</span>'
      +'<button class="btn btn-text btn-sm" data-v="'+esc(p)+'" onclick="qmRemove(this)">删除</button></div>'
    ).join(""):'<div style="font-size:12px;color:var(--text-tertiary)">暂无短语，在下方添加</div>';
  };
  async function savePhrases(list){
    try{
      await invoke("set_quick_phrases",{list});
      window.__QUICK_PHRASES__=list;
      renderQuickModal();
    }catch(e){showToast("保存短语失败："+e)}
  }
  window.qmAdd=async function(){
    const inp=document.getElementById("qmInput");
    const v=((inp&&inp.value)||"").trim();
    if(!v){showToast("短语不能为空");return}
    if(window.__QUICK_PHRASES__.includes(v)){showToast("短语已存在");return}
    if(inp)inp.value="";
    await savePhrases(window.__QUICK_PHRASES__.concat([v]));
  };
  window.qmRemove=async function(btn){await savePhrases(window.__QUICK_PHRASES__.filter(x=>x!==btn.dataset.v))};

  /* ---- 2.8 聊天记录导出（e2e 显式 dest 直写；UI 走保存对话框） ---- */
  window.exportChat=async function(destOverride){
    const s=activeSessionObj();
    if(!s||s.mass){showToast("请先选择一个要导出的会话");return}
    const m=M(s.peer)||{};
    const lines=["LANMate 聊天记录 · "+(m.name||s.peer),
      "导出时间："+new Date().toLocaleString(),
      "".padEnd(40,"-")];
    s.messages.forEach(msg=>{
      const who=msg.from==="me"?"我":(msg.from==="sys"?"系统":(m.name||"对方"));
      let t=msg.text||"";
      if(msg.type==="file")t="[文件] "+((msg.file&&msg.file.name)||"");
      if(msg.type==="image")t="[图片] "+((msg.file&&msg.file.name)||"");
      if(msg.type==="voice")t="[语音] "+fmtDur((msg.file&&msg.file.ms)||0);
      lines.push("["+msg.time+"] "+who+": "+t);
    });
    const content=lines.join("\r\n");
    let dest=destOverride;
    if(!dest){
      try{
        dest=await dlg.save({defaultPath:"LANMate-"+(m.name||s.peer)+"-"+Date.now()+".txt",
          filters:[{name:"文本文件",extensions:["txt"]}]});
      }catch(e){showToast("调起保存对话框失败："+e);return}
      if(!dest)return;
    }
    try{
      const p=await invoke("export_chat_text",{dest,content});
      showToast("聊天记录已导出："+p);
    }catch(e){showToast("导出失败："+e)}
  };

  /* ---- 2.5 拖拽文件到聊天窗直接发送（Rust DragDrop 事件 → 同 FILE| 协议） ---- */
  listen("drag-drop-file",ev=>{
    const paths=(ev.payload&&ev.payload.paths)||[];
    if(paths.length)window.__handleDroppedFiles(paths);
  });
  window.__handleDroppedFiles=async function(paths){
    const s=(state.chatTab==="msg")?activeSessionObj():null;
    if(!s){showToast("请先在左侧选择一个会话，再拖入文件发送");return}
    const m=M(s.peer);
    if(!m||!m.online){showToast("对方已离线，无法发送文件");return}
    let sent=0,zipped=0;
    for(const p of paths){
      /* 文件夹拖入：先打包为 zip，再走既有文件协议（接收端拿到 zip 自行解压） */
      let realPath=p,note="";
      const kind=await invoke("path_kind",{path:p}).catch(()=>"file");
      if(kind==="dir"){
        showToast("正在后台打包文件夹（仅打包不二次压缩）…");
        const z=await invoke("zip_folder",{path:p}).catch(e=>{showToast("打包文件夹失败："+e);return null});
        if(!z)continue;
        realPath=z.path;zipped++;
        note="（已打包为 "+z.name+"）";
      }
      const r=await invoke("offer_add",{path:realPath}).catch(e=>{showToast("共享失败："+e);return null});
      if(!r)continue;
      sent++;
      s.messages.push({from:"me",type:"file",time:nowTime(),
        file:{name:r.name,size:fmtSize(r.size),fid:r.id,dir:"out",state:"shared",peerId:s.peer}});
      invoke("send_chat",{peerId:s.peer,text:"FILE|"+r.id+"|"+r.name+"|"+r.size}).then(res=>{
        if(!res.ok){
          s.messages.push({from:"sys",type:"sys",text:"通知发送失败："+(res.error||"未知原因"),time:nowTime()});
          if(state.page==="chat")renderChatRight();
        }
      }).catch(()=>{});
    }
    if(sent){
      renderChatRight();
      showToast("已发送 "+sent+" 个文件"+(zipped?"（含 "+zipped+" 个文件夹打包）":"")+"（对方聊天窗可直接下载）");
    }
  };


  /* ---- 4. 剪贴板图片：粘贴后先挂到输入框（附件条），点发送/Enter 时随文本一起发出 ---- */
  let pendingImg=null;
  window.renderImgAttach=function(){
    const box=$("#imgAttach");if(!box)return;
    if(!pendingImg){box.classList.remove("has");box.innerHTML="";return}
    box.classList.add("has");
    box.innerHTML='<img src="'+pendingImg.url+'" title="点击移除" onclick="removePendingImg()">'
      +'<div class="img-attach-info"><div class="img-attach-name">'+esc(pendingImg.name)+'</div>'
      +'<div>'+esc(fmtSize(pendingImg.file.size))+' · 将随消息一起发送</div></div>'
      +'<button class="img-attach-x" title="移除" onclick="removePendingImg()">✕</button>';
  };
  window.removePendingImg=function(){
    if(pendingImg&&pendingImg.url)URL.revokeObjectURL(pendingImg.url);
    pendingImg=null;renderImgAttach();
  };
  function attachPendingImg(f){
    if(state.chatTab==="room")state.chatTab="msg";
    if(state.page!=="chat")showPage("chat");else renderChat();
    if(pendingImg&&pendingImg.url)URL.revokeObjectURL(pendingImg.url);
    const ts=new Date();const pad=n=>String(n).padStart(2,"0");
    pendingImg={file:f,url:URL.createObjectURL(f),
      name:"截图 "+ts.getFullYear()+"-"+pad(ts.getMonth()+1)+"-"+pad(ts.getDate())+" "+pad(ts.getHours())+pad(ts.getMinutes())+pad(ts.getSeconds())+".png"};
    renderImgAttach();
    if(!activeSessionObj()&&state.chatTab!=="mass")showToast("截图已就绪：请在左侧选择一个会话，再点击发送");
    const input=$("#chatInput");if(input)input.focus();
  }
  /* ---- 截图发送：全屏选区窗口（ui/shot.html）框选后，把裁剪结果挂到输入框 ---- */
  listen("screenshot-captured",ev=>{
    const d=ev.payload||{};
    if(!d.data){showToast("截图失败：没有取到图像");return}
    const bin=atob(d.data),u=new Uint8Array(bin.length);
    for(let i=0;i<bin.length;i++)u[i]=bin.charCodeAt(i);
    attachPendingImg(new File([u],"截图.png",{type:"image/png"}));
  });
  listen("screenshot-failed",ev=>showToast("截图失败："+((ev.payload&&ev.payload.error)||"未知原因")));
  listen("screenshot-saved",ev=>{
    const p=(ev.payload&&ev.payload.path)||"";
    showBanner("截图已保存到接收目录",p,"success",()=>{if(p)invoke("open_path",{path:p}).catch(()=>{})});
  });
  window.startScreenshot=async function(){
    try{await invoke("open_screenshot_window")}catch(e){showToast("截图失败："+e)}
  };
  /* 图片分片上传 → 本机共享（fid 供任意对端经文件站拉取）；单发/群发共用 */
  async function buildImageOffer(file, displayName){
    const ts=new Date();
    const pad=n=>String(n).padStart(2,"0");
    const name=displayName||("截图 "+ts.getFullYear()+"-"+pad(ts.getMonth()+1)+"-"+pad(ts.getDate())+" "+pad(ts.getHours())+pad(ts.getMinutes())+pad(ts.getSeconds())+".png");
    const sid=await invoke("img_begin",{name});
    const buf=new Uint8Array(await file.arrayBuffer());
    const CHUNK=300*1024;
    for(let off=0;off<buf.length;off+=CHUNK){
      let bin="";
      const end=Math.min(off+CHUNK,buf.length);
      for(let i=off;i<end;i+=0x8000)
        bin+=String.fromCharCode.apply(null,buf.subarray(i,Math.min(i+0x8000,end)));
      await invoke("img_chunk",{sid,b64:btoa(bin)});
    }
    return invoke("img_finish",{sid});
  }
  async function pasteImageSend(file, displayName){
    const s=(state.chatTab==="msg")?activeSessionObj():null;
    if(!s){showToast("请先选择一个会话再发送图片");return}
    const m=M(s.peer);
    if(!m||!m.online){showToast("对方已离线，无法发送图片");return}
    showToast("正在发送图片…");
    try{
      const offer=await buildImageOffer(file,displayName);
      s.messages.push({from:"me",type:"image",time:nowTime(),
        file:{img:true,name:offer.name,size:fmtSize(offer.size),fid:offer.id,dir:"out",state:"shared",peerId:s.peer}});
      renderChatRight();
      invoke("send_chat",{peerId:s.peer,text:"IMG|"+offer.id+"|"+offer.name+"|"+offer.size}).then(r=>{
        if(!r.ok){
          s.messages.push({from:"sys",type:"sys",text:"图片发送失败："+(r.error||"未知原因"),time:nowTime()});
          if(state.page==="chat")renderChatRight();
        }
      }).catch(()=>{});
    }catch(e){showToast("图片发送失败："+e)}
  }
  /* 群发图片：共享一次，逐台发 IMG| 通知（对端各自经文件站拉取预览/下载） */
  async function massImageSend(file, displayName, ids){
    if(window.__e2eTrace)__e2eTrace("massimg-enter");
    showToast("正在群发图片（"+ids.length+" 台）…");
    try{
      const offer=await buildImageOffer(file,displayName);
      if(window.__e2eTrace)__e2eTrace("massimg-offer:"+String(offer.id).slice(0,12)+"/n"+ids.length);
      let mass=SESSIONS.find(s=>s.mass);
      if(!mass){mass={id:"__mass__",peer:"__mass__",unread:0,pinned:false,mass:true,messages:[]};SESSIONS.push(mass)}
      mass.messages.push({from:"me",type:"mass",text:"[图片] "+offer.name,time:nowTime(),massCount:ids.length});
      renderChatRight();
      let ok=0;
      for(const id of ids){
        const r=await invoke("send_chat",{peerId:id,text:"IMG|"+offer.id+"|"+offer.name+"|"+offer.size}).catch(()=>null);
        if(r&&r.ok)ok++;
        else{
          if(window.__e2eTrace)__e2eTrace("massimg-sendfail:"+((r&&r.error)||"null-invoke").slice(0,40)+"->"+id.slice(0,12));
          showToast("发往 "+((M(id)||{name:id}).name)+" 失败："+((r&&r.error)||"发送失败"));
        }
      }
      if(window.__e2eTrace)__e2eTrace("massimg-done:"+ok);
      showToast("图片已群发："+ok+" / "+ids.length+" 台成功");
    }catch(e){
      if(window.__e2eTrace)__e2eTrace("massimg-EX:"+String(e&&e.message||e).slice(0,60));
      showToast("群发图片失败："+e);
    }
  }

  /* ---- 4.5 抖一抖：NUDGE| 消息，对方窗口抖动并响铃；本机按钮 5 秒内只能点一次 ---- */
  let knockCtx=null;
  function playKnock(){
    try{
      const AC=window.AudioContext||window.webkitAudioContext;if(!AC)return;
      if(!knockCtx)knockCtx=new AC();
      const thump=t0=>{
        const o=knockCtx.createOscillator(),g=knockCtx.createGain();
        o.type="triangle";
        o.frequency.setValueAtTime(220,t0);o.frequency.exponentialRampToValueAtTime(80,t0+.13);
        g.gain.setValueAtTime(.0001,t0);g.gain.exponentialRampToValueAtTime(.7,t0+.012);g.gain.exponentialRampToValueAtTime(.0001,t0+.18);
        o.connect(g);g.connect(knockCtx.destination);o.start(t0);o.stop(t0+.22);
      };
      const hit=()=>{const t=knockCtx.currentTime+.02;thump(t);thump(t+.2)};
      if(knockCtx.state==="suspended")knockCtx.resume().then(hit).catch(()=>{});else hit();
    }catch(e){}
  }
  function nudgeShake(){
    try{
      const b=document.body;
      b.classList.remove("nudge-shake");void b.offsetWidth;b.classList.add("nudge-shake");
      setTimeout(()=>b.classList.remove("nudge-shake"),900);
    }catch(e){}
    playKnock();
  }
  window.sendNudge=function(){
    if(state.chatTab==="mass"){showToast("群发模式不支持抖一抖");return}
    const s=activeSessionObj();if(!s){showToast("请先选择一个会话");return}
    const btn=document.getElementById("nudgeBtn");
    if(btn&&btn.dataset.cool==="1"){showToast("别太频繁，5 秒后才能再抖一次");return}
    if(btn){btn.dataset.cool="1";setTimeout(()=>{if(btn)delete btn.dataset.cool},5000)}
    invoke("send_chat",{peerId:s.peer,text:"NUDGE|"}).then(r=>{
      if(!r.ok){showToast("抖动没有送达："+(r.error||"对方已离线"));return}
      s.messages.push({from:"me",type:"sys",text:"你向对方发送了一个抖动",time:nowTime()});
      if(state.activeSession===s.id&&state.page==="chat")renderChatRight();
    }).catch(e=>showToast("抖动没有送达："+e));
  };

  /* ---- 4.6 语音消息：按住说话，松开后发送；VOICE|fid|name|size|时长毫秒 ---- */
  function fmtDur(ms){return Math.max(1,Math.round(ms/1000))+"″"}
  /* 按容器格式（而不是编码）定扩展名：webm 和 ogg 都可能用 opus 编码 */
  function voiceExt(mime){
    if(/webm/.test(mime))return "webm";
    if(/mp4/.test(mime))return "m4a";
    if(/ogg|opus/.test(mime))return "ogg";
    return "webm";
  }
  let rec=null,voiceHeld=false;
  async function voiceStart(){
    if(state.chatTab==="mass"){showToast("群发模式不支持语音");return}
    const s=activeSessionObj();
    if(!s){showToast("请先选择一个会话再发语音");return}
    const m=M(s.peer);
    if(!m||!m.online){showToast("对方已离线，无法发送语音");return}
    if(!navigator.mediaDevices||!window.MediaRecorder){showToast("当前系统不支持录音");return}
    let stream;
    try{stream=await navigator.mediaDevices.getUserMedia({audio:true})}
    catch(e){
      showToast(e&&e.name==="NotAllowedError"?"麦克风权限被拒绝，请在弹出的提示里选择允许"
        :(e&&e.name==="NotFoundError"?"没有检测到麦克风":"无法使用麦克风："+((e&&e.message)||e)));
      return;
    }
    /* 首次使用时权限提示会占住时间，等用户松开按钮才拿到麦克风：这次不录，提示重新按住 */
    if(!voiceHeld){stream.getTracks().forEach(t=>t.stop());showToast("请按住「按住说话」不放来录音");return}
    let mr;
    try{
      const mime=["audio/webm;codecs=opus","audio/webm","audio/mp4","audio/ogg;codecs=opus"]
        .find(t=>MediaRecorder.isTypeSupported(t))||"";
      mr=mime?new MediaRecorder(stream,{mimeType:mime}):new MediaRecorder(stream);
    }catch(e){stream.getTracks().forEach(t=>t.stop());showToast("当前系统不支持录音");return}
    const chunks=[];
    mr.ondataavailable=ev=>{if(ev.data&&ev.data.size)chunks.push(ev.data)};
    rec={mr,chunks,stream,session:s,start:Date.now(),timer:0};
    mr.start(250);
    const btn=document.getElementById("voiceBtn");
    if(btn)btn.classList.add("rec");
    showToast("录音中…松开发送，Esc 取消");
    const tick=()=>{
      if(!rec)return;
      const secs=Math.floor((Date.now()-rec.start)/1000);
      /* 按钮标签保持短小：长度变化会撑动工具栏 */
      if(btn)btn.textContent="● "+secs+" 秒";
      if(secs>=60){voiceStop(true);return}
      rec.timer=setTimeout(tick,200);
    };
    tick();
  }
  function voiceStop(send){
    if(!rec)return;
    const r=rec;rec=null;
    clearTimeout(r.timer);
    const btn=document.getElementById("voiceBtn");
    if(btn){btn.classList.remove("rec");btn.textContent="🎙 按住说话"}
    const ms=Date.now()-r.start;
    r.mr.onstop=()=>{
      r.stream.getTracks().forEach(t=>t.stop());
      if(!send)return;
      if(ms<600){showToast("说话时间太短");return}
      voiceSend(r.session,new Blob(r.chunks,{type:r.mr.mimeType}),ms);
    };
    try{r.mr.stop()}catch(e){r.stream.getTracks().forEach(t=>t.stop())}
  }
  async function voiceSend(s,blob,ms){
    const m=M(s.peer);
    if(!m||!m.online){showToast("对方已离线，语音没有发出");return}
    const d=new Date(),pad=n=>String(n).padStart(2,"0");
    const name="语音 "+pad(d.getHours())+"."+pad(d.getMinutes())+"."+pad(d.getSeconds())+"."+voiceExt(blob.type);
    try{
      /* 录音文件走粘贴图片的上传通道：存进本机共享目录，对方经文件站拉取 */
      const offer=await buildImageOffer(new File([blob],name,{type:blob.type}),name);
      s.messages.push({from:"me",type:"voice",time:nowTime(),
        file:{name:offer.name,size:fmtSize(offer.size),fid:offer.id,dir:"out",state:"shared",peerId:s.peer,ms}});
      renderChatRight();
      const r=await invoke("send_chat",{peerId:s.peer,text:"VOICE|"+offer.id+"|"+offer.name+"|"+offer.size+"|"+ms})
        .catch(e=>({ok:false,error:String(e)}));
      if(!r.ok){
        s.messages.push({from:"sys",type:"sys",text:"语音发送失败："+(r.error||"未知原因"),time:nowTime()});
        if(state.page==="chat")renderChatRight();
      }
    }catch(e){showToast("语音发送失败："+e)}
  }
  let voiceAudio=null,voicePlaying=null;
  window.voiceToggle=function(el,url){
    if(!voiceAudio){
      voiceAudio=new Audio();
      voiceAudio.onended=()=>{if(voicePlaying){voicePlaying.classList.remove("playing");voicePlaying=null}};
    }
    if(voicePlaying===el){voiceAudio.pause();voicePlaying.classList.remove("playing");voicePlaying=null;return}
    if(voicePlaying)voicePlaying.classList.remove("playing");
    voicePlaying=el;el.classList.add("playing");
    voiceAudio.src=url;
    voiceAudio.play().catch(()=>{el.classList.remove("playing");voicePlaying=null;showToast("语音播放失败：对方可能已下线")});
  };
  const voiceBtn=document.getElementById("voiceBtn");
  if(voiceBtn){
    voiceBtn.addEventListener("pointerdown",ev=>{
      if(ev.button!==0)return;
      ev.preventDefault();
      voiceHeld=true;
      try{voiceBtn.setPointerCapture(ev.pointerId)}catch(e){}
      voiceStart();
    });
    voiceBtn.addEventListener("pointerup",()=>{voiceHeld=false;voiceStop(true)});
    voiceBtn.addEventListener("pointercancel",()=>{voiceHeld=false;voiceStop(false)});
    voiceBtn.addEventListener("lostpointercapture",()=>{if(voiceHeld){voiceHeld=false;voiceStop(false)}});
    /* 键盘操作：按钮聚焦后按住空格 = 按住说话（Esc 取消照旧） */
    voiceBtn.addEventListener("keydown",ev=>{
      if(ev.key!==" "||ev.repeat||rec)return;
      ev.preventDefault();voiceHeld=true;voiceStart();
    });
    voiceBtn.addEventListener("keyup",ev=>{
      if(ev.key!==" ")return;
      ev.preventDefault();voiceHeld=false;voiceStop(true);
    });
  }
  document.addEventListener("keydown",ev=>{
    if(ev.key==="Escape"&&rec){voiceStop(false);showToast("已取消录音")}
  });
  /* 无人值守联测入口：模拟「按住说话若干毫秒后松开」（与鼠标按住、松开调用的是同一组函数） */
  window.__e2eVoiceHold=async function(ms){
    voiceHeld=true;await voiceStart();
    await new Promise(r=>setTimeout(r,ms));
    voiceStop(true);
  };
  document.addEventListener("paste",ev=>{
    const items=ev.clipboardData&&ev.clipboardData.items;
    if(!items)return;
    for(const it of items){
      if(it.kind==="file"&&it.type.startsWith("image/")){
        const f=it.getAsFile();
        if(f){ev.preventDefault();attachPendingImg(f);return}
      }
    }
  });

  /* ---- 聊天输入框：拖顶边上下调整高度（替换原右下角小三角） ---- */
  (function(){
    const rz=document.getElementById("chatResizer"),ta=document.getElementById("chatInput");
    if(!rz||!ta)return;
    let drag=null;
    function apply(px){
      const h=Math.max(46,Math.min(Math.round(window.innerHeight*0.5),Math.round(px)));
      ta.dataset.minH=String(h);ta.style.height=h+"px";
    }
    rz.addEventListener("mousedown",e=>{
      if(e.button!==0)return;e.preventDefault();
      drag={y:e.clientY,h:ta.getBoundingClientRect().height};
      rz.classList.add("dragging");document.body.style.cursor="ns-resize";
      const mv=ev=>{if(drag)apply(drag.h+(drag.y-ev.clientY))};
      const up=()=>{drag=null;rz.classList.remove("dragging");document.body.style.cursor="";
        window.removeEventListener("mousemove",mv);window.removeEventListener("mouseup",up)};
      window.addEventListener("mousemove",mv);window.addEventListener("mouseup",up);
    });
  })();

  /* ---- 4b. 传送（原名批量分发）：选文件/文件夹→选设备→逐台 AUTOPULL 推送，对方自动接收 ---- */
  async function addDispatchPaths(paths){
    let added=0;
    for(const raw of paths){
      let p=raw;
      const kind=await invoke("path_kind",{path:p}).catch(()=>"file");
      if(kind==="dir"){
        showToast("正在后台打包文件夹（仅打包不二次压缩）…");
        const z=await invoke("zip_folder",{path:p}).catch(e=>{showToast("打包文件夹失败："+e);return null});
        if(!z)continue;
        p=z.path;
      }
      const r=await invoke("offer_add",{path:p}).catch(e=>{showToast((p.split(/[\\/]/).pop()||p)+"："+e);return null});
      if(r){
        if(!state.d.files.find(f=>f.fid===r.id))
          state.d.files.push({name:r.name,size:fmtSize(r.size),fid:r.id,bytes:r.size});
        added++;
      }
    }
    renderWizard("d");
    if(added)showToast("已添加 "+added+" 项（发送时自动共享）");
  }
  window.addDispatchFile=async function(){
    try{
      const paths=await dlg.open({multiple:true,title:"选择要分发的文件"});
      if(!paths)return;
      await addDispatchPaths(Array.isArray(paths)?paths:[paths]);
    }catch(e){
      showToast("选择文件失败："+e);
    }
  };
  window.addDispatchFolder=async function(){
    try{
      const p=await dlg.open({directory:true,multiple:false,title:"选择要发送的文件夹"});
      if(!p)return;
      await addDispatchPaths(Array.isArray(p)?p:[p]);
    }catch(e){showToast("选择文件夹失败："+e)}
  };
  try{
    listen("tauri://drag-drop",ev=>{
      const paths=ev.payload&&ev.payload.paths;
      if(!paths||!paths.length)return;
      if(state.page==="dispatch")addDispatchPaths(Array.isArray(paths)?paths:[paths]);
    });
  }catch(e){}
  async function sendDispatchRow(r,cb){
    r.state="run";r.pct=0;renderWizard("d");
    let okCount=0,failMsg="";
    for(const f of state.d.files){
      try{
        const res=await invoke("send_chat",{peerId:r.id,text:"AUTOPULL|"+f.fid+"|"+f.name+"|"+(f.bytes||0)});
        if(res&&res.ok)okCount++;else failMsg=(res&&res.error)||"发送失败";
      }catch(e){failMsg=String(e)}
      r.pct=Math.round(okCount/Math.max(1,state.d.files.length)*100);renderWizard("d");
    }
    if(okCount===state.d.files.length&&state.d.files.length){r.state="ok";r.pct=100}
    else{r.state="fail";r.pct=100;r.reason=failMsg||"部分文件未送达"}
    renderWizard("d");
    if(cb)cb();
  }
  window.startDispatch=async function(){
    if(!state.d.targets.size||!state.d.files.length)return;
    const targets=[...state.d.targets];
    state.d.dispatchRows=targets.map(id=>{const m=M(id);if(!m)return null;
      return {id,name:m.name,online:m.online,state:m.online?"wait":"queue",pct:0,reason:""}}).filter(Boolean);
    state.d.step=3;state.d.running=true;renderWizard("d");
    const rows=state.d.dispatchRows;
    for(const r of rows){
      if(r.state==="queue")continue;   // 离线机器排队，可稍后手动重试
      await new Promise(res=>sendDispatchRow(r,res));
    }
    const ok=rows.filter(r=>r.state==="ok").length,q=rows.filter(r=>r.state==="queue").length,fail=rows.filter(r=>r.state==="fail").length;
    state.d.running=false;
    showBanner("分发完成","已送达 "+ok+" / 离线排队 "+q+(fail?" / 失败 "+fail:"")+" · 对方机器将自动接收文件","success",()=>{showPage("dispatch");renderWizard("d")});
  };
  window.retryDispatchFailed=async function(){
    const rows=(state.d.dispatchRows||[]).filter(r=>r.state==="fail");
    if(!rows.length){showToast("没有失败项");return}
    state.d.running=true;
    for(const r of rows)await new Promise(res=>sendDispatchRow(r,res));
    state.d.running=false;renderWizard("d");showToast("重试完成");
  };
  window.retryOne=function(kind,id){
    if(kind!=="d")return;   // 软件部署向导未开发
    const r=(state.d.dispatchRows||[]).find(x=>x.id===id);
    if(!r)return;
    state.d.running=true;
    sendDispatchRow(r,()=>{state.d.running=false;renderWizard("d")});
  };
  /* 行渲染覆写：去掉原型假速率，真实语义为"发送中" */
  window.dispatchRowHTML=function(r){
    const tag=r.state==="wait"?'<span class="tag gray">等待</span>'
      :r.state==="run"?'<span class="tag brand">发送中</span>'
      :r.state==="ok"?'<span class="tag ok">已送达</span>'
      :r.state==="queue"?'<span class="tag warn">离线排队</span>'
      :`<span class="tag err">失败</span><span style="font-size:12px;color:var(--danger)">${esc(r.reason||"")}</span>`;
    const prog=r.state==="queue"?'<span style="font-size:12px;color:var(--text-tertiary)">—</span>'
      :`<div class="progress ${r.state==="ok"?"done":r.state==="fail"?"fail":""}"><i style="width:${r.pct}%"></i></div><span class="mono" style="margin-left:8px">${Math.round(r.pct)}%</span>`;
    const act=r.state==="fail"?`<button class="btn btn-text btn-sm" onclick="retryOne('d','${r.id}')">重试</button>`:"";
    return `<tr><td><b>${esc(r.name)}</b></td><td>${tag}</td><td><div style="display:flex;align-items:center">${prog}</div></td><td class="mono">${r.state==="run"?"发送中…":"—"}</td><td style="text-align:right">${act}</td></tr>`;
  };

  /* ---- 5. 文件站：我的共享 ---- */
  window.renderFileStation=async function(){
    const mine=$("#fsMine"),others=$("#fsOthers"),tr=$("#fsTransfers");
    $$("#fsTabs button").forEach(b=>b.classList.toggle("active",b.dataset.ftab===state.fsTab));
    if(state.fsTab==="mine"){
      mine.style.display="";others.style.display="none";if(tr)tr.style.display="none";
      const offers=await invoke("offer_list").catch(()=>[]);
      const ip=selfInfo?selfInfo.addr:"本机";
      mine.innerHTML=`
        <div class="addr-card">
          <div style="flex:1;min-width:0"><div class="addr">${esc(stationBaseUrl())}</div>
          <div class="addr-sub">文件保存目录（非安装目录，可在「设置 → 传输」更改）：${esc(recvDir||"默认目录")}</div></div>
          <div style="display:flex;gap:6px;align-items:center;flex-shrink:0"><button class="btn btn-secondary btn-sm" onclick="copyShareAddr()">复制</button><button class="btn btn-text btn-sm" onclick="openRecvDir()">打开目录</button></div>
        </div>
        <div style="font-size:13px;font-weight:600;margin:12px 0 8px">我的共享文件（${offers.length}）</div>
        <table class="table"><thead><tr><th>文件名</th><th class="num">大小</th><th>状态</th><th style="text-align:right">操作</th></tr></thead><tbody>
        ${offers.length?offers.map(o=>`<tr class="hoverable">
          <td><span class="fs-ico">${fileIco(o.name)[0]}</span>${esc(o.name)}</td>
          <td class="num">${fmtSize(o.size)}</td>
          <td><span class="dot on" style="display:inline-block;vertical-align:-1px"></span> 共享中</td>
          <td style="text-align:right"><button class="btn btn-danger btn-sm" onclick="stopShare('${o.id}')">停止共享</button></td></tr>`).join("")
        :'<tr><td colspan="4"><div class="empty-state">暂无共享文件</div></td></tr>'}
        </tbody></table>
        <div style="margin-top:12px"><button class="btn btn-secondary btn-sm" onclick="pickShareFiles()">＋ 添加文件</button></div>`;
    }else if(state.fsTab==="others"){
      mine.style.display="none";others.style.display="flex";if(tr)tr.style.display="none";
      renderSharerList();renderFsBrowser();
    }else{
      mine.style.display="none";others.style.display="none";
      if(tr){tr.style.display="flex";renderTransfers()}
    }
  };
  window.copyShareAddr=function(){
    const url=stationBaseUrl();
    const ok=()=>showToast("已复制 "+url);
    if(navigator.clipboard&&navigator.clipboard.writeText)navigator.clipboard.writeText(url).then(ok,()=>fallbackCopy(url,ok));
    else fallbackCopy(url,ok);
  };
  window.pickShareFiles=async function(){
    try{
      const paths=await dlg.open({multiple:true,title:"选择要共享的文件"});
      if(!paths)return;
      const list=Array.isArray(paths)?paths:[paths];
      for(const p of list){
        const r=await invoke("offer_add",{path:p}).catch(e=>{showToast("添加失败："+e);return null});
        if(r)showToast("已共享："+r.name);
      }
      renderFileStation();
    }catch(e){showToast("选择文件失败："+e)}
  };
  window.stopShare=async function(id){
    await invoke("offer_remove",{id}).catch(()=>{});
    showToast("已停止共享");renderFileStation();
  };

  /* ---- 6. 文件站：浏览对端共享 ---- */
  let sharerPeers=[];
  window.renderSharerList=async function(){
    const peers=await invoke("get_peers").catch(()=>[]);
    sharerPeers=peers;
    if(state.activeSharer>=sharerPeers.length)state.activeSharer=0;
    const fc=$("#fsOnlineCnt");if(fc)fc.textContent=sharerPeers.length;
    $("#sharerList").innerHTML='<div style="font-size:12px;color:var(--text-tertiary);padding:4px 8px">在线共享者（'+sharerPeers.length+'）</div>'
      +sharerPeers.map((p,i)=>`<div class="sharer-item ${state.activeSharer===i?"active":""}" onclick="state.activeSharer=${i};state.fsPath='/';renderSharerList();renderFsBrowser()">
        <div class="avatar" style="background:${avColor(p.user)}">${esc(p.user.charAt(0))}</div>
        <div style="min-width:0"><div style="font-size:13px;font-weight:600">${esc(p.user)}</div><div class="mono">${p.addr}</div></div></div>`).join("");
  };
  window.renderFsBrowser=async function(){
    const p=sharerPeers[state.activeSharer];
    const box=$("#fsBrowser");
    if(!p){box.innerHTML='<div class="empty-state">当前没有其他在线机器</div>';return}
    box.innerHTML='<div class="fs-bar"><span class="crumb"><b>'+esc(p.user)+'</b> 的文件站 / 根目录</span><button class="btn btn-secondary btn-sm" onclick="renderFsBrowser()">刷新</button></div><div class="scroll-area"><div class="empty-state">加载中…</div></div>';
    let files=[];
    try{files=await invoke("fetch_peer_files",{peerId:p.id})}
    catch(e){
      box.innerHTML='<div class="fs-bar"><span class="crumb"><b>'+esc(p.user)+'</b> 的文件站</span></div><div class="scroll-area"><div class="empty-state">读取失败：'+esc(String(e))+'</div></div>';
      return;
    }
    box.innerHTML=`
      <div class="fs-bar"><span class="crumb"><b>${esc(p.user)}</b> 的文件站 / 根目录</span>
        <button class="btn btn-secondary btn-sm" onclick="renderFsBrowser()">刷新</button></div>
      <div class="scroll-area">
      ${files.length?`<table class="table"><thead><tr><th>名称</th><th class="num">大小</th><th style="text-align:right">操作</th></tr></thead><tbody>
        ${files.map(f=>`<tr class="hoverable">
          <td><span class="fs-ico">${fileIco(f.name)[0]}</span>${esc(f.name)}</td>
          <td class="num">${fmtSize(f.size)}</td>
          <td style="text-align:right"><button class="btn btn-text btn-sm" onclick="startDownload('${p.id}','${f.id}','${esc(f.name).replace(/'/g,"\\'")}')">下载</button></td></tr>`).join("")}
        </tbody></table>`:'<div class="empty-state">对方暂无共享文件</div>'}
      </div>`;
  };
  /* 下载（带去重：同一文件同时只允许一个任务） */
  const activeDl=new Set();
  const fidLocalPath={};   // fid -> 已下载落盘的本地路径（含重启后从收件箱恢复）
  const jsq=v=>String(v==null?"":v).replace(/\\/g,"\\\\").replace(/'/g,"\\'");
  function dirOfPath(p){const s=String(p||"");const i=Math.max(s.lastIndexOf("\\"),s.lastIndexOf("/"));return i>0?s.slice(0,i):s}
  async function findLocalFileFor(fid,name){
    const cands=[];
    if(fid&&fidLocalPath[fid])cands.push(fidLocalPath[fid]);
    if(fid)INBOX.filter(r=>r.fid===fid&&r.path).forEach(r=>cands.push(r.path));
    if(name)INBOX.filter(r=>r.name===name&&r.path).forEach(r=>cands.push(r.path));
    for(const p of cands){
      const kind=await invoke("path_kind",{path:p}).catch(()=>"missing");
      if(kind==="file")return p;
    }
    return "";
  }
  window.openSharedLocal=async function(fid,name){
    const p=await findLocalFileFor(fid,name);
    if(p){invoke("open_path",{path:p}).catch(e=>showToast("打开失败："+e))}
    else{
      showToast("未找到本地文件（可能已被移动或删除），已打开接收目录");
      invoke("open_path",{path:recvDir}).catch(()=>{});
    }
    if(state.page==="chat")renderChatRight();
  };
  window.startDownload=function(peerId,fileId,name,auto,stay){
    if(activeDl.has(fileId)){
      if(!auto)showToast("该文件已在下载中，可在 文件站 → 传输管理 查看进度");
      if(!auto&&!stay)showPage("transfers");
      return;
    }
    activeDl.add(fileId);
    const peer=sharerPeers.find(x=>x.id===peerId)||M(peerId)||{name:"对端"};
    const t={id:fileId,dir:"in",name,peer:peer.name||peer.user||"对端",size:"—",pct:0,rate:"连接中…",eta:"…",fid:fileId,peerId};
    TRANSFERS.active.push(t);updateStatusbar();
    if(!auto&&!stay){
      showBanner("已创建下载任务",name+" ← "+(peer.name||peer.user||"对端"),"brand",()=>showPage("transfers"));
      showPage("transfers");renderTransfers();
    }else{
      if(!auto&&stay)showBanner("开始下载",name+" 已保存到接收目录（完成后可直接点卡片上的「打开」）","brand",()=>showPage("transfers"));
      renderTransfers();
    }
    if(state.page==="chat")renderChatRight();
    invoke("download_file",{peerId,fileId}).catch(e=>{
      activeDl.delete(fileId);
      const i=TRANSFERS.active.findIndex(x=>x.id===fileId);
      if(i>-1){
        TRANSFERS.failed.unshift({id:"f"+Date.now(),dir:"in",name,peer:t.peer,reason:String(e)});
        TRANSFERS.active.splice(i,1);
      }
      renderTransfers();updateStatusbar();
      if(state.page==="chat")renderChatRight();
    });
  };
  window.openSharer=function(pid){
    const i=sharerPeers.findIndex(x=>x.id===pid);
    state.fsTab="others";
    $$("#fsTabs button").forEach(x=>x.classList.toggle("active",x.dataset.ftab==="others"));
    showPage("files");
    if(i>-1)state.activeSharer=i;
    renderSharerList();renderFsBrowser();
  };

  /* ---- 6b. 资产概览：本机直读 + 对端按需拉取（AssetQuery/AssetReport） ---- */
  const ASSET={local:null,localLoading:false,peers:{}};   // peers[id] = report | {loading} | {error:msg}
  function fmtUptime(s){
    const d=Math.floor(s/86400),h=Math.floor(s%86400/3600),m=Math.floor(s%3600/60);
    return d?d+" 天 "+h+" 小时":(h?h+" 小时 "+m+" 分":m+" 分钟");
  }
  function assetCardHTML(report){
    const memPct=report.mem_total_mb?Math.round((report.mem_total_mb-report.mem_avail_mb)/report.mem_total_mb*100):0;
    const disks=(report.disks||[]).map(d=>{
      const usedPct=d.total_gb>0?Math.min(100,Math.round((d.total_gb-d.free_gb)/d.total_gb*100)):0;
      return `<div class="disk-row"><div class="lbl"><span>${esc(d.mount)} ${esc(d.name||"")}</span><span>${d.free_gb} GB 可用 / 共 ${d.total_gb} GB</span></div>
        <div style="height:6px;background:var(--bg-hover);border-radius:3px;overflow:hidden"><div style="width:${usedPct}%;height:100%;background:var(--brand-600)"></div></div></div>`;
    }).join("");
    return `<div class="kv"><span class="k">操作系统</span><span class="v">${esc(report.os)} (${esc(report.arch)})</span></div>
      <div class="kv"><span class="k">CPU</span><span class="v">${esc(report.cpu)} · ${report.cpu_cores} 核</span></div>
      <div class="kv"><span class="k">内存</span><span class="v">${fmtSize(report.mem_avail_mb*1024*1024)} 可用 / 共 ${fmtSize(report.mem_total_mb*1024*1024)}（已用 ${memPct}%）</span></div>
      <div class="kv"><span class="k">开机时长</span><span class="v">${fmtUptime(report.uptime_secs)}</span></div>
      <div class="kv"><span class="k">网络接口</span><span class="v">${esc((report.nets||[]).join(" · ")||"—")}</span></div>
      <div class="kv"><span class="k">LanMate 版本</span><span class="v">v${esc(report.lanmate_version)}</span></div>
      ${disks?`<div style="margin-top:8px"><div style="font-size:12px;color:var(--text-secondary);margin-bottom:4px">磁盘</div>${disks}</div>`:""}`;
  }
  function renderAssets(){
    const body=document.getElementById("assetBody");if(!body)return;
    let html="";
    html+=ASSET.local
      ?`<div class="asset-card wide"><h4>🖥️ 本机 · ${esc(ASSET.local.hostname)}<span class="sub">直读 · 无网络</span></h4>${assetCardHTML(ASSET.local)}</div>`
      :`<div class="asset-card wide"><h4>🖥️ 本机<span class="sub">${ASSET.localLoading?"读取中…":"未加载"}</span></h4><div style="font-size:12px;color:var(--text-tertiary)">正在读取本机信息…</div></div>`;
    const on=MACHINES.filter(m=>m.online);
    if(on.length){
      html+=`<h4 style="margin:16px 0 0;font-size:13px">局域网机器（${on.length} 台在线）</h4><div class="asset-grid" style="margin-top:12px">`;
      for(const m of on){
        const st=ASSET.peers[m.id];
        let inner;
        if(!st) inner=`<div style="font-size:12px;color:var(--text-tertiary);margin-bottom:12px">尚未获取对方硬件信息</div><button class="btn btn-secondary btn-sm" onclick="openAssetModal('${m.id}')">查看资产</button>`;
        else if(st.loading) inner=`<div style="font-size:12px;color:var(--text-tertiary)">获取中…（对方需确认在线）</div>`;
        else if(st.error) inner=`<div style="font-size:12px;color:#c0392b;margin-bottom:12px">${esc(st.error)}</div><button class="btn btn-secondary btn-sm" onclick="openAssetModal('${m.id}')">重试</button>`;
        else inner=assetCardHTML(st);
        html+=`<div class="asset-card"><h4>${esc(m.name)}<span class="sub">${esc(m.ip||"")}</span></h4>${inner}</div>`;
      }
      html+=`</div>`;
    }else{
      html+=`<div style="font-size:12px;color:var(--text-tertiary);margin-top:16px">局域网内暂无其他在线机器</div>`;
    }
    // 网卡实时流量（独立卡片，每 2 秒刷新一次）
    html+=`<div class="asset-card wide" id="netTrafficCard"><h4>📈 网卡实时流量<span class="sub">每 2 秒采样</span></h4><div id="netTraffic" class="mono" style="font-size:12px">采样中…</div></div>`;
    body.innerHTML=html;
    refreshNetTraffic();
  }
  window.renderAssets=renderAssets;
  async function refreshNetTraffic(){
    const box=document.getElementById("netTraffic");
    if(!box)return;
    try{
      const list=await invoke("net_traffic");
      if(!document.getElementById("netTraffic"))return;
      const fmt=b=>b<1024?b+" B/s":b<1048576?(b/1024).toFixed(1)+" KB/s":(b/1048576).toFixed(2)+" MB/s";
      box.innerHTML=(list||[]).length
        ?list.map(n=>'<div style="display:flex;gap:16px;padding:3px 0"><span style="flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">'+esc(n.name)+'</span><span style="width:90px;text-align:right">↓ '+fmt(n.rx_bps)+'</span><span style="width:90px;text-align:right">↑ '+fmt(n.tx_bps)+'</span></div>').join("")
        :'<span style="color:var(--text-tertiary)">没有可用的网卡</span>';
    }catch(e){box.innerHTML='<span style="color:var(--text-tertiary)">读取失败</span>'}
  }
  setInterval(()=>{if(document.getElementById("netTraffic"))refreshNetTraffic()},2000);
  async function loadLocalAsset(){
    if(ASSET.local||ASSET.localLoading)return;
    ASSET.localLoading=true;renderAssets();
    try{ASSET.local=await invoke("get_local_asset")}catch(e){console.error("get_local_asset",e)}
    ASSET.localLoading=false;
    if(state.page==="assets")renderAssets();
  }
  window.openAssetModal=async function(peerId){
    const m=M(peerId);if(!m){showToast("设备不在线");return}
    openModal("assetModal");
    document.getElementById("assetModalTitle").textContent="资产详情 · "+m.name;
    document.getElementById("assetModalBody").innerHTML='<div style="font-size:13px;color:var(--text-tertiary)">正在拉取对方硬件信息…</div>';
    ASSET.peers[peerId]={loading:true};
    if(state.page==="assets")renderAssets();
    try{
      const r=await invoke("query_peer_asset",{peerId});
      ASSET.peers[peerId]=r;
      document.getElementById("assetModalBody").innerHTML=`<div class="asset-card wide" style="border:none;padding:0">${assetCardHTML(r)}</div>`;
      if(state.page==="assets")renderAssets();
    }catch(e){
      ASSET.peers[peerId]={error:String(e)};
      document.getElementById("assetModalBody").innerHTML=`<div style="font-size:13px;color:#c0392b">拉取失败：${esc(String(e))}</div>`;
      if(state.page==="assets")renderAssets();
    }
  };
  listen("asset-query-inbound",ev=>{
    const d=ev.payload||{};
    showToast((d.from_name||"对方")+" 查看了你的设备资产信息");
  });
  loadLocalAsset();

  /* ---- 7. 下载进度 / 完成 ---- */
  let lastTrRender=0;
  listen("download-progress",ev=>{
    const d=ev.payload;
    const t=TRANSFERS.active.find(x=>x.id===d.id);
    if(!t)return;
    const now=Date.now();
    if(t._lt&&d.received>t._lr){
      const sp=(d.received-t._lr)/Math.max(1,now-t._lt)*1000;
      t._speed=t._speed?t._speed*0.6+sp*0.4:sp;
    }
    t._lr=d.received;t._lt=now;
    /* 进度单调不减：断点续传/并发场景下收到回退值时不回退显示 */
    t.pct=Math.max(t.pct||0,d.total?Math.min(100,d.received/d.total*100):0);
    t.size=fmtSize(d.total);
    t.rate=t._speed>0?(fmtSize(t._speed)+"/s"):"计算中…";
    t.eta=t._speed>0?fmtEta((d.total-d.received)/t._speed):"…";
    const ts=Date.now();
    if(ts-lastTrRender>250){lastTrRender=ts;if(state.transferTab==="active")renderTransfers()}
    updateStatusbar();
  });
  listen("download-done",ev=>{
    const d=ev.payload;
    /* 后端对重复发起的拒绝事件：忽略，绝不能把正在下载的那条任务误杀进“失败” */
    if(!d.ok&&d.error&&d.error.includes("已在下载中"))return;
    activeDl.delete(d.id);
    if(d.ok&&d.path&&d.id)fidLocalPath[d.id]=d.path;
    if(d.ok)refreshInbox();   /* 收件箱：后端已在落盘时登记，这里刷新列表与角标 */
    const i=TRANSFERS.active.findIndex(x=>x.id===d.id);
    if(i<0){if(state.page==="chat")renderChatRight();return}
    const t=TRANSFERS.active[i];
    if(!d.ok&&d.error==="已取消"){
      /* 暂停（可续传）：保留在“进行中”，继续按钮会从断点续传 */
      if(!t.paused)t.paused=true;
      t.rate="已暂停";t.eta="可续传";
      renderTransfers();updateStatusbar();return;
    }
    TRANSFERS.active.splice(i,1);
    if(d.ok){
      TRANSFERS.done.unshift({id:"d"+Date.now(),fid:t.fid||d.id,dir:"in",name:t.name,peer:t.peer,size:t.size,path:d.path||"",day:"今天",time:nowTime()});
      const p=d.path||"";
      showBanner("传输完成",t.name+" 已保存到 "+(p||recvDir)+"（点击打开所在文件夹）","success",
        ()=>{if(p)invoke("open_path",{path:p}).catch(()=>showPage("transfers"));else showPage("transfers")});
    }else{
      TRANSFERS.failed.unshift({id:"f"+Date.now(),dir:"in",name:t.name,peer:t.peer,reason:d.error||"未知错误"});
      showBanner("传输失败",t.name+"："+(d.error||"未知错误"),"error");
    }
    renderTransfers();updateStatusbar();
    if(state.page==="chat")renderChatRight();
  });
  /* 暂停 / 继续：真实取消 + 断点续传 */
  window.togglePause=function(id,p){
    const t=TRANSFERS.active.find(x=>x.id===id);
    if(!t)return;
    if(p){
      t.paused=true;t.rate="已暂停";t.eta="可续传";
      invoke("cancel_download",{fileId:id}).catch(()=>{});
      renderTransfers();updateStatusbar();showToast("已暂停（保留断点，可继续）");
    }else{
      t.paused=false;t.rate="重连中…";t.eta="…";
      invoke("download_file",{peerId:t.peerId,fileId:t.fid}).catch(()=>{});
      renderTransfers();updateStatusbar();
    }
  };
  window.cancelTransfer=function(id){
    invoke("cancel_download",{fileId:id}).catch(()=>{});
    activeDl.delete(id);
    TRANSFERS.active=TRANSFERS.active.filter(t=>t.id!==id);
    renderTransfers();updateStatusbar();showToast("已取消任务（已下载部分保留断点）");
  };
  (function(){
    const btn=document.getElementById("pauseAllBtn");
    if(!btn)return;
    btn.addEventListener("click",()=>{
      const list=TRANSFERS.active.filter(t=>!t.paused&&!t.queued);
      if(!list.length){showToast("当前没有正在进行的下载任务");return}
      list.forEach(t=>togglePause(t.id,true));
      showToast("已全部暂停（共 "+list.length+" 个任务，保留断点可续传）");
    });
  })();
  /* 传输记录“打开文件夹”：定位到本地文件（真实 open_path，替换原型演示按钮） */
  window.openTransferPath=async function(id){
    const t=TRANSFERS.done.find(x=>x.id===id);
    let p=t&&t.path;
    /* 兜底：历史记录缺路径（旧版本留下的记录等）时按文件名在接收目录里找 */
    if(!p&&t&&t.name){try{p=await invoke("find_received",{name:t.name})}catch(e){}}
    if(!p){
      showToast("未找到本地文件，已打开接收目录");
      invoke("open_path",{path:recvDir}).catch(()=>{});
      return;
    }
    invoke("open_path",{path:p}).catch(e=>showToast("打开失败："+e));
  };

  /* ---- 7b. 收件箱：收到的文件记录（后端 SQLite 持久化，重启后仍能找到） ---- */
  let INBOX=[];
  window.refreshInbox=async function(){
    try{INBOX=await invoke("received_list")}catch(e){INBOX=[]}
    INBOX.forEach(r=>{if(r.fid&&r.path)fidLocalPath[r.fid]=r.path});
    const c=$("#cntInbox");if(c)c.textContent=INBOX.length;
    if(state.transferTab==="inbox")renderTransfers();
    if(state.page==="chat"&&state.chatTab!=="room")renderChatRight();
  };
  /* 文件已被移动或删除时退回到接收目录，不让按钮“点了没反应” */
  window.openInboxPath=async function(id){
    const r=INBOX.find(x=>x.id===id);
    if(!r)return;
    let p=r.path;
    const kind=await invoke("path_kind",{path:p}).catch(()=>"missing");
    if(kind!=="file"){showToast("未找到本地文件，已打开接收目录");p=recvDir}
    invoke("open_path",{path:p}).catch(e=>showToast("打开失败："+e));
  };
  window.forgetInbox=async function(id){
    try{await invoke("received_forget",{id});await refreshInbox();showToast("已删除记录（文件仍保留在接收目录）")}
    catch(e){showToast("操作失败："+e)}
  };
  window.clearInbox=async function(){
    try{await invoke("received_clear");await refreshInbox();showToast("已清空收件记录")}
    catch(e){showToast("操作失败："+e)}
  };
  function inboxTime(ts){
    if(!ts)return"";
    const d=new Date(+ts),p=n=>String(n).padStart(2,"0");
    return p(d.getMonth()+1)+"-"+p(d.getDate())+" "+p(d.getHours())+":"+p(d.getMinutes());
  }
  refreshInbox();

  window.renderTransfers=function(){
    $("#cntActive").textContent=TRANSFERS.active.length;
    $("#cntDone").textContent=TRANSFERS.done.length;
    $("#cntFailed").textContent=TRANSFERS.failed.length;
    const ci=$("#cntInbox");if(ci)ci.textContent=INBOX.length;
    const tab=state.transferTab;
    /* 操作按钮只在对当前页签有意义时出现：空列表不摆无效按钮 */
    const clearBtn=document.getElementById("clearDoneBtn"),pauseAll=document.getElementById("pauseAllBtn");
    if(clearBtn)clearBtn.style.display=(tab==="done"&&TRANSFERS.done.length)?"":"none";
    if(pauseAll)pauseAll.style.display=(tab==="active"&&TRANSFERS.active.length)?"":"none";
    const empty=(icon,title,desc,acts)=>'<div class="empty-state"><span class="empty-ico"><svg class="ic"><use href="#'+icon+'"/></svg></span>'
      +'<div class="empty-title">'+title+'</div>'+(desc?'<div class="empty-desc">'+desc+'</div>':'')
      +(acts?'<div class="empty-acts">'+acts+'</div>':'')+'</div>';
    const sendAct='<button class="btn btn-primary btn-sm" onclick="showPage(\'dispatch\')">传送</button>';
    const dirAct='<button class="btn btn-secondary btn-sm" onclick="openRecvDir()">打开接收目录</button>';
    const box=$("#transferList");
    if(tab==="active"){
      if(!TRANSFERS.active.length){box.innerHTML=empty("ic-transfer","没有进行中的传输","发送或接收文件时，进度会实时显示在这里",sendAct+dirAct);return}
      box.innerHTML=TRANSFERS.active.map(t=>{
        if(t.queued)return rowHTML(t,`<span class="tag warn">排队中</span><span style="font-size:12px;color:var(--warning)">（${t.queueNote}）</span>`,
          `<button class="btn btn-danger btn-sm" onclick="removeQueue('${t.id}')">移除队列</button>`);
        const paused=t.paused;
        const l2=`<div class="progress ${paused?"paused":""}"><i style="width:${t.pct}%"></i></div>
          <span class="mono tr-txt t-pct">${Math.round(t.pct)}%</span><span class="mono tr-txt t-rate">${paused?"已暂停":t.rate}</span><span class="mono tr-txt t-eta">${paused?"可续传":t.eta}</span>`;
        const acts=(paused?
          `<button class="btn btn-secondary btn-sm" onclick="togglePause('${t.id}',false)">继续</button>`:
          `<button class="btn btn-secondary btn-sm" onclick="togglePause('${t.id}',true)">暂停</button>`)
          +`<button class="btn btn-danger btn-sm" onclick="cancelTransfer('${t.id}')">取消</button>`;
        return rowHTML(t,l2,acts);
      }).join("");
    }else if(tab==="done"){
      if(!TRANSFERS.done.length){box.innerHTML=empty("ic-clock","还没有已完成的传输","发送或接收完成的文件会保留在这里，点「打开文件夹」可直达本地文件",sendAct+dirAct);return}
      let html="",day="";
      TRANSFERS.done.forEach(t=>{
        if(t.day!==day){day=t.day;html+=`<div class="done-sep">${day}</div>`}
        html+=rowHTML(t,`<span class="tag ok">已完成</span><span class="mono">${t.time}</span>`,
          `<button class="btn btn-text btn-sm" onclick="openTransferPath('${t.id}')">打开文件夹</button>`);
      });
      box.innerHTML=html;
    }else if(tab==="inbox"){
      if(!INBOX.length){box.innerHTML=empty("ic-file","还没有收到过文件","对方发来的文件、浏览器上传的文件都会记录在这里",dirAct);return}
      box.innerHTML='<div class="done-sep" style="display:flex;align-items:center;gap:12px">收到的文件会记录在这里，重启后仍保留'
        +'<button class="btn btn-text btn-sm" style="margin-left:auto" onclick="clearInbox()">清空记录</button></div>'
        +INBOX.map(r=>rowHTML({id:"in"+r.id,dir:"in",name:r.name,peer:r.peer||(window.__I18N__?window.__I18N__.t("浏览器上传"):"浏览器上传")},
          `<span class="mono">${inboxTime(r.ts)}</span><span class="mono">${fmtSize(+(r.size||0))}</span>`,
          `<button class="btn btn-text btn-sm" onclick="openInboxPath(${r.id})">打开文件夹</button>
           <button class="btn btn-text btn-sm" onclick="forgetInbox(${r.id})">删除记录</button>`)).join("");
    }else{
      if(!TRANSFERS.failed.length){box.innerHTML=empty("ic-info","没有失败的传输","发送失败的任务会出现在这里，可一键重试",sendAct);return}
      box.innerHTML=TRANSFERS.failed.map(t=>rowHTML(t,
        `<span class="tag err">失败</span><span style="font-size:12px;color:var(--danger)">${esc(t.reason)}</span>`,
        `<button class="btn btn-secondary btn-sm" onclick="retryTransfer('${t.id}')">重试</button>
         <button class="btn btn-text btn-sm" onclick="removeFailed('${t.id}')">删除记录</button>`)).join("");
    }
  };

  /* ---- 8. 传文件 / 文件卡片 / 图片消息 ---- */
  /* 传文件 → 本机共享 + FILE| 协议通知对方（聊天框直接出现下载卡片） */
  window.sendFileTo=async function(m){
    if(!m)return;
    if(!m.online){showToast(m.name+" 离线，无法发送");return}
    try{
      const paths=await dlg.open({multiple:true,title:"选择要发给 "+m.name+" 的文件"});
      if(!paths)return;
      const list=Array.isArray(paths)?paths:[paths];
      const s=ensureSession(m.id);
      for(const p of list){
        const r=await invoke("offer_add",{path:p}).catch(e=>{showToast("共享失败："+e);return null});
        if(!r)continue;
        /* 图片扩展名自动升级为图片消息（IMG| 协议）：双方都渲染为可预览的图片气泡 */
        const isImg=/\.(png|jpe?g|gif|webp|bmp)$/i.test(r.name);
        s.messages.push({from:"me",type:isImg?"image":"file",time:nowTime(),
          file:{img:isImg,name:r.name,size:fmtSize(r.size),fid:r.id,dir:"out",state:"shared",peerId:m.id}});
        invoke("send_chat",{peerId:m.id,text:(isImg?"IMG|":"FILE|")+r.id+"|"+r.name+"|"+r.size}).then(res=>{
          if(!res.ok){
            s.messages.push({from:"sys",type:"sys",text:"通知发送失败："+(res.error||"未知原因"),time:nowTime()});
            if(state.page==="chat")renderChatRight();
          }
        }).catch(()=>{});
      }
      if(state.page==="chat"&&state.activeSession===s.id)renderChatRight();
      showBanner("文件已共享","已通知 "+m.name+" 接收","success",()=>showPage("files"));
    }catch(e){showToast("发送失败："+e)}
  };
  /* 聊天 📎 文件：有活动会话直接发给对端，否则进文件站共享 */
  window.chatShareFile=function(){
    const s=activeSessionObj();
    if(s&&state.chatTab==="msg"){
      const m=M(s.peer);
      if(m){sendFileTo(m);return}
    }
    pickShareFiles();
  };
  /* 文件卡片 / 图片下载：优先按 fid 直取，兼容旧消息按文件名匹配；聊天卡片发起时留在当前页 */
  window.downloadShared=async function(peerId,ref,name){
    try{
      if(ref&&ref.startsWith("f-")){startDownload(peerId,ref,name,false,true);return}
      const files=await invoke("fetch_peer_files",{peerId});
      const f=files.find(x=>x.name===name);
      if(!f){showToast("对方文件站上未找到「"+name+"」（可能已停止共享）");return}
      startDownload(peerId,f.id,name,false,true);
    }catch(e){showToast("获取对方文件列表失败："+e)}
  };
  /* 图片放大灯箱：点击图片气泡查看大图（已下载则打开所在文件夹，否则下载） */
  window.openLightbox=function(url,name,fid,peerId){
    const lb=$("#imgLightbox");if(!lb)return;
    const img=$("#lightboxImg");if(img)img.src=url;
    const nm=$("#lightboxName");if(nm)nm.textContent=name||"图片预览";
    const btn=$("#lightboxDl");
    if(btn){
      if(fid&&peerId){
        btn.style.display="";
        if(fidLocalPath[fid]){
          btn.textContent="打开";
          btn.onclick=async function(){closeLightbox();openSharedLocal(fid,name||"")};
        }else{
          btn.textContent="下载";
          btn.onclick=function(){closeLightbox();downloadShared(peerId,fid,name||"")};
        }
      }
      else btn.style.display="none";
    }
    lb.classList.add("open");
  };
  window.closeLightbox=function(){
    const lb=$("#imgLightbox");if(lb)lb.classList.remove("open");
    const img=$("#lightboxImg");if(img)img.src="";
  };
  /* 覆盖气泡渲染：文件卡片（带 fid）+ 图片消息（可预览可下载） */
  const _bubbleHTML=window.bubbleHTML;
  window.bubbleHTML=function(msg,s,idx){
    /* 语音消息气泡：点一下播放 / 暂停，音频直接从对方的文件站读取 */
    if(msg.type==="voice"&&msg.file){
      const me=msg.from==="me",f=msg.file;
      const url=stationURL(me?null:s.peer,f.fid);
      return `<div class="msg-row ${me?"me":""}" style="max-width:70%"><div class="msg-col">${me?"":`<div class="msg-name">${esc((M(s.peer)||{}).name||"")}</div>`}
        <div class="bubble"><div class="voice-msg" onclick="voiceToggle(this,'${url}')" title="点击播放">
          <button type="button" class="voice-play">▶</button><span class="voice-wave"></span><span class="voice-dur">${esc(fmtDur(f.ms||0))}</span></div>
        <div class="msg-badge-row"><span class="m-time">${msg.time}</span></div></div></div></div>`;
    }
    if((msg.type==="file"||msg.type==="image")&&msg.file&&msg.file.state==="shared"){
      const me=msg.from==="me";
      const f=msg.file;
      /* 图片扩展名的文件消息也按图片气泡渲染（兼容 FILE| 协议发来的图片） */
      const asImage=msg.type==="image"||/\.(png|jpe?g|gif|webp|bmp)$/i.test(f.name||"");
      const localP=(f.fid&&fidLocalPath[f.fid])||"";
      let dlBtn="";
      if(f.fid&&!me){
        if(activeDl.has(f.fid))dlBtn='<button class="btn btn-secondary btn-sm" disabled>下载中…</button>';
        else if(localP)dlBtn='<button class="btn btn-primary btn-sm" onclick="openSharedLocal(\''+jsq(f.fid)+'\',\''+jsq(f.name)+'\')">打开</button>';
        else dlBtn='<button class="btn btn-primary btn-sm" onclick="downloadShared(\''+jsq(f.peerId)+'\',\''+jsq(f.fid)+'\',\''+jsq(f.name)+'\')">下载</button>';
      }
      if(asImage){
        const url=stationURL(me?null:s.peer,f.fid);
        const nm=String(f.name).replace(/'/g,"\\'");
        return `<div class="msg-row ${me?"me":""}" style="max-width:70%"><div class="msg-col">${me?"":`<div class="msg-name">${esc((M(s.peer)||{}).name||"")}</div>`}
          <div class="bubble"><img class="img-msg" src="${url}" alt="${esc(f.name)}" title="点击放大"
            onerror="this.outerHTML='<div class=&quot;img-fallback&quot;>🖼 ${esc(f.name)}（${esc(f.size)}）· 预览不可用，<a href=&quot;javascript:void(0)&quot; onclick=&quot;downloadShared(&apos;${f.peerId}&apos;,&apos;${f.fid||""}&apos;,&apos;${String(f.name).replace(/'/g,"\\\\&apos;")}&apos;)&quot; style=&quot;color:var(--brand-600)&quot;>点此下载</a></div>'"
            onclick="openLightbox('${url}','${nm}','${f.fid||""}','${f.peerId}')"/>
          <div class="msg-badge-row"><span class="m-time">${msg.time}</span></div></div></div></div>`;
      }
      const[ico,cls]=fileIco(f.name);
      /* 待确认的分发文件：多一个「信任并接收」 */
      const nm=String(f.name).replace(/\\/g,"\\\\").replace(/'/g,"\\'");
      const trustBtn=(f.pending&&f.fid&&!me)?'<button class="btn btn-text btn-sm" onclick="trustAndDownload(\''+f.peerId+'\',\''+f.fid+'\',\''+nm+'\')">信任并接收</button>':"";
      const acts=me?"":trustBtn+dlBtn;
      const sub=me?"<span style='color:var(--success)'>✓ 已共享 · 对方可下载</span>":(localP?'<span style="color:var(--success)">✓ 已下载</span>':"");
      const savedLine=(!me&&localP)?`<div style="font-size:11px;color:var(--text-tertiary);margin-top:3px;max-width:240px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap" title="已保存到 ${esc(localP)}（点「打开」在文件夹中定位）">保存位置：${esc(dirOfPath(localP))}</div>`:"";
      return `<div class="msg-row ${me?"me":""}" style="max-width:70%"><div class="msg-col">${me?"":`<div class="msg-name">${esc((M(s.peer)||{}).name||"")}</div>`}
        <div class="bubble"><div class="file-card">
          <div class="file-ico ${cls}">${ico}</div>
          <div style="min-width:0"><div class="f-name">${esc(f.name)}</div><div class="f-sub"><span class="mono">${esc(f.size)}</span>${sub}</div>${savedLine}</div>
          <div class="f-actions">${acts}</div>
        </div><div class="msg-badge-row"><span class="m-time">${msg.time}</span></div></div></div></div>`;
    }
    return _bubbleHTML(msg,s,idx);
  };
  /* 批量传文件 → 共享后提示 */
  const _massFromSelect=window.massFromSelect;
  window.massFromSelect=function(kind){
    if(kind==="file"){pickShareFiles();return}
    _massFromSelect(kind);
  };
  /* 刷新设备（真实重查在线表） */
  document.getElementById("scanBtn").addEventListener("click",async function(){
    this.disabled=true;this.textContent="刷新中…";
    await refreshPeers();
    this.disabled=false;this.textContent="刷新设备";
    showToast("已刷新：当前在线 "+MACHINES.length+" 台");
  });
  /* 传输记录：清空已完成 / 打开接收目录 */
  window.clearDoneTransfers=function(){
    TRANSFERS.done.length=0;renderTransfers();updateStatusbar();showToast("已清空已完成记录");
  };
  window.openRecvDir=function(){
    invoke("open_path",{path:recvDir}).catch(e=>showToast("打开失败："+e));
  };
  /* 设置：更改接收目录（自动建目录、校验可写并持久化，重启后仍生效） */
  window.applyRecvDir=async function(path){
    const inp=document.getElementById("setRecvDirInput");
    try{
      const next=await invoke("set_recv_dir",{path:String(path||"").trim()});
      recvDir=next;
      if(inp)inp.value=next;
      showToast("接收目录已保存："+next+"（重启后仍生效）");
      return true;
    }catch(e){
      if(inp)inp.value=recvDir;
      showToast("设置接收目录失败："+e);
      return false;
    }
  };
  window.changeRecvDir=async function(){
    try{
      const p=await dlg.open({directory:true,title:"选择接收文件保存目录"});
      if(!p)return;
      await applyRecvDir(Array.isArray(p)?p[0]:p);
    }catch(e){showToast("选择目录失败："+e)}
  };
  window.resetRecvDir=async function(){
    try{
      const def=await invoke("default_recv_dir_get");
      await applyRecvDir(def);
    }catch(e){showToast("恢复默认目录失败："+e)}
  };
  (function(){
    const inp=document.getElementById("setRecvDirInput");
    if(!inp)return;
    inp.value=recvDir;
    inp.title="可直接输入或粘贴目录路径，回车或失焦保存";
    inp.addEventListener("change",()=>{
      const v=inp.value.trim();
      if(v&&v!==recvDir)applyRecvDir(v);else inp.value=recvDir;
    });
    inp.addEventListener("keydown",ev=>{if(ev.key==="Enter"){ev.preventDefault();inp.blur()}});
  })();
  /* 设置：本机昵称回填 + 保存（持久化；广播每轮取最新身份，其他人 2 秒内可见） */
  const nick=document.getElementById("setNickname");
  if(nick&&selfInfo)nick.value=selfInfo.user;
  window.saveNickname=async function(){
    const inp=document.getElementById("setNickname");
    const v=(inp.value||"").trim();
    if(!v){showToast("昵称不能为空");return}
    try{
      await invoke("set_nickname",{nickname:v});
      if(selfInfo)selfInfo.user=v;
      showToast("昵称已保存为「"+v+"」");
    }catch(e){showToast("保存失败："+e)}
  };
  /* 设置：在线状态 / 个性签名（随下一轮广播对其他人生效） */
  try{
    const st=document.getElementById("setStatus");
    const sg=document.getElementById("setSignature");
    if(st&&selfInfo&&selfInfo.status)st.value=selfInfo.status;
    if(sg&&selfInfo&&selfInfo.signature)sg.value=selfInfo.signature;
  }catch(e){}
  window.saveProfile=async function(){
    const st=document.getElementById("setStatus");
    const sg=document.getElementById("setSignature");
    const status=(st&&st.value)||"online";
    const signature=((sg&&sg.value)||"").trim();
    try{
      await invoke("set_status",{status,signature});
      if(selfInfo){selfInfo.status=status;selfInfo.signature=signature||null}
      showToast("身份信息已保存");
    }catch(e){showToast("保存失败："+e)}
  };

  /* ---- 8.4b 接收策略：自动接收分发文件 / 信任的设备（默认自动接收，与旧版一致） ---- */
  /* 本机版本与运行平台（接收策略、安装、自更新几节都依赖） */
  window.__SELF_INFO__={version:"?",exePath:"",os:"",arch:""};
  try{window.__SELF_INFO__=await invoke("self_update_info")}catch(e){}
  try{
    const v=window.__SELF_INFO__&&window.__SELF_INFO__.version;
    if(v&&v!=="?"){
      const sv=document.getElementById("stVersion");if(sv){sv.textContent="v"+v;sv.title="当前版本 v"+v}
      const av=document.getElementById("aboutVersion");if(av)av.textContent="版本 "+v;
    }
  }catch(e){}
  const SELF_OS=window.__SELF_INFO__.os, SELF_ARCH=window.__SELF_INFO__.arch;
  const IS_MAC=SELF_OS==="macos";
  /* 其它布尔开关（「不接收文件」「启动时不显示窗口」）：开关上标 data-bool="配置键"，
     状态与保存都走后端 config；Linux 关闭即退出、没有可靠的托盘，「启动时不显示窗口」没有意义，隐藏 */
  const BOOL_SWITCH_TIPS={
    block_incoming:["已开启：不接收对方发来的文件","已关闭：恢复接收文件"],
    start_hidden:["已开启：启动后不显示窗口，驻留托盘","已关闭：启动时显示主窗口"]
  };
  // 远程部署只在 Windows 有意义
  if(SELF_OS!=="windows"){const el=document.getElementById("deployModeRow");if(el)el.style.display="none"}
  if(SELF_OS==="linux"){const el=document.getElementById("setStartHidden");if(el)el.closest(".set-row").style.display="none"}
  try{recvPolicy=await invoke("recv_policy_get")}catch(e){}
  renderRemarkList();
  $$("[data-bool]").forEach(async el=>{
    const key=el.dataset.bool;
    try{el.classList.toggle("on",await invoke("bool_setting_get",{key}))}catch(e){}
    el.addEventListener("click",async()=>{
      const on=!el.classList.contains("on");
      try{
        await invoke("bool_setting_set",{key,value:on});
        el.classList.toggle("on",on);
        if(key==="block_incoming")recvPolicy.block=on;
        if(key==="allow_deploy")recvPolicy.allow_deploy=on;
        if(key==="deploy_execute")recvPolicy.deploy_execute=on;
        const tip=BOOL_SWITCH_TIPS[key];showToast(tip?(on?tip[0]:tip[1]):"已保存");
      }catch(e){showToast("设置失败："+e)}
    });
  });
  /* ---- 设置扩展（v0.19.0）：侧栏菜单显隐 / 截图全局快捷键 / 部署确认三档 ---- */
  const NAV_KEYS=["files","dispatch","deploy","assets","tools","notes"];
  function applyHiddenNav(list){
    const hidden=Array.isArray(list)?list.filter(k=>NAV_KEYS.includes(k)):[];
    $$(".sidenav .nav-item[data-page]").forEach(el=>{
      const p=el.dataset.page;
      if(NAV_KEYS.includes(p))el.style.display=hidden.includes(p)?"none":"";
    });
    $$("[data-nav-visible]").forEach(el=>el.classList.toggle("on",!hidden.includes(el.dataset.navVisible)));
    if(hidden.includes(state.page))showPage("machines");
  }
  (async function(){
    let hidden=[];
    try{hidden=await invoke("hidden_nav_get")}catch(e){}
    applyHiddenNav(hidden);
    $$("[data-nav-visible]").forEach(el=>{
      el.addEventListener("click",async ev=>{
        ev.preventDefault();
        const key=el.dataset.navVisible;
        const cur=hidden.slice();
        const next=cur.includes(key)?cur.filter(k=>k!==key):cur.concat(key);
        try{
          hidden=await invoke("hidden_nav_set",{items:next});
          applyHiddenNav(hidden);
        }catch(e){showToast("保存菜单显示设置失败："+e)}
      });
    });
  })();
  (function(){
    const inp=document.getElementById("shotHotkeyInput");
    if(!inp)return;
    let recording=false,prev="";
    const refreshPlaceholder=()=>{inp.placeholder=inp.value?"点击录入新快捷键":"未设置（点击录入快捷键）"};
    invoke("screenshot_hotkey_get").then(v=>{if(!recording){inp.value=v||"";refreshPlaceholder()}}).catch(()=>{});
    const save=async hk=>{
      try{
        const v=await invoke("screenshot_hotkey_set",{hotkey:hk});
        inp.value=v||"";refreshPlaceholder();
        showToast(v?("截图快捷键已设为 "+v+"，立即生效"):"已禁用全局截图快捷键");
      }catch(e){
        inp.value=prev;refreshPlaceholder();
        showToast("快捷键设置失败："+e);
      }
    };
    window.clearShotHotkey=()=>{recording=false;save("")};
    window.resetShotHotkey=()=>{recording=false;save("Alt+Shift+A")};
    inp.addEventListener("focus",()=>{
      recording=true;prev=inp.value;inp.value="请按下组合键…（Esc 取消）";
    });
    inp.addEventListener("click",()=>{if(!recording){recording=true;prev=inp.value;inp.value="请按下组合键…（Esc 取消）"}});
    inp.addEventListener("blur",()=>{
      if(recording){recording=false;inp.value=prev;refreshPlaceholder()}
    });
    inp.addEventListener("keydown",ev=>{
      if(!recording)return;
      ev.preventDefault();ev.stopPropagation();
      if(ev.key==="Escape"){recording=false;inp.value=prev;refreshPlaceholder();inp.blur();return}
      if(/^(Control|Shift|Alt|Meta)(Left|Right)$/.test(ev.code||""))return;
      const parts=[];
      if(ev.ctrlKey)parts.push("Ctrl");
      if(ev.altKey)parts.push("Alt");
      if(ev.shiftKey)parts.push("Shift");
      if(ev.metaKey)parts.push("Super");
      let key=ev.code||String(ev.key||"").toUpperCase();
      const mKey=key.match(/^Key([A-Z])$/);if(mKey)key=mKey[1];
      const mDig=key.match(/^Digit([0-9])$/);if(mDig)key=mDig[1];
      if(!key)return;
      const combo=parts.concat(key).join("+");
      recording=false;
      save(combo).then(()=>inp.blur());
    },true);
  })();
  (function(){
    const sel=document.getElementById("setDeployMode");
    if(!sel)return;
    const cur=recvPolicy.deploy_mode||(recvPolicy.allow_deploy?(recvPolicy.deploy_execute?"always":"ask"):"off");
    sel.value=cur;
    sel.addEventListener("change",async()=>{
      try{
        recvPolicy=await invoke("deploy_mode_set",{mode:sel.value});
        const m=sel.value;
        showToast(m==="off"?"远程部署已关闭：对方发来的安装包按普通文件处理":m==="ask"?"已设为每次询问：收到部署请求会弹窗由你决定":"已设为自动安装：收到已验证身份的部署包将自动下载运行（请谨慎开启）");
      }catch(e){
        sel.value=recvPolicy.deploy_mode||"off";
        showToast("保存部署设置失败："+e);
      }
    });
  })();
  /* ---- 8.4c 浏览器访问文件站：手机等设备用浏览器打开地址，即可下载共享文件、上传到接收目录 ---- */
  function stationHttpPort(){return (selfInfo&&selfInfo.http_port)||43112}
  function stationBaseUrl(){return "http://"+((selfInfo&&selfInfo.addr)||"127.0.0.1")+":"+stationHttpPort()}
  function fillBrowserUrl(){
    const url=stationBaseUrl();
    ["browserUrl","myStationAddr"].forEach(id=>{const el=document.getElementById(id);if(el)el.textContent=url});
  }
  fillBrowserUrl();
  window.copyStationUrl=function(){
    const url=stationBaseUrl();
    const done=()=>showToast("已复制 "+url+"，在手机或其它设备的浏览器里打开即可");
    if(navigator.clipboard&&navigator.clipboard.writeText){
      navigator.clipboard.writeText(url).then(done,()=>fallbackCopy(url,done));
    }else fallbackCopy(url,done);
  };
  function fallbackCopy(text,done){
    const ta=document.createElement("textarea");ta.value=text;document.body.appendChild(ta);ta.select();
    try{document.execCommand("copy");done()}catch(e){showToast("复制失败，请手动输入："+text)}
    ta.remove();
  }
  listen("browser-upload",ev=>{
    const d=ev.payload||{};
    refreshInbox();   /* 浏览器上传的文件同样进收件箱 */
    showBanner("收到浏览器上传的文件","「"+(d.name||"文件")+"」（"+fmtSize(+(d.size||0))+"）已保存到接收目录","success",
      ()=>{invoke("open_path",{path:d.dir}).catch(()=>{})});
  });
  /* ---- 界面主题：浅色 / 深色 / 跟随系统（保存在配置里，启动时先用本地缓存避免闪烁） ---- */
  function effectiveTheme(v){
    if(v==="dark"||v==="light")return v;
    try{return window.matchMedia("(prefers-color-scheme: dark)").matches?"dark":"light"}catch(e){return "light"}
  }
  function applyTheme(v){
    const root=document.documentElement;
    if(v==="dark"||v==="light")root.dataset.theme=v;else delete root.dataset.theme;
    try{localStorage.setItem("lanmate.theme",v)}catch(e){}
    const sel=document.getElementById("setTheme");if(sel)sel.value=v||"system";
    const eff=effectiveTheme(v);
    const use=document.getElementById("themeIconUse");
    if(use)use.setAttribute("href",eff==="dark"?"#ic-sun":"#ic-moon");
    const btn=document.getElementById("themeToggleBtn");
    if(btn)btn.title=eff==="dark"?"切换到浅色主题":"切换到深色主题";
  }
  /* ---- 语言：中文 / 英文（英文为试用版：按文本查表替换，查不到的保持中文） ---- */
  let lang="zh";
  try{lang=await invoke("lang_get")}catch(e){}
  if(window.__I18N__)window.__I18N__.set(lang);
  {
    const sel=document.getElementById("setLang");
    if(sel)sel.value=(lang==="en")?"en":"zh";
    if(sel)sel.addEventListener("change",async()=>{
      try{await invoke("lang_set",{lang:sel.value});if(window.__I18N__)window.__I18N__.set(sel.value)}
      catch(e){showToast("设置失败："+e)}
    });
  }
  let theme="system";
  try{theme=await invoke("theme_get")}catch(e){}
  applyTheme(theme);
  {
    const sel=document.getElementById("setTheme");
    if(sel)sel.addEventListener("change",async()=>{
      try{await invoke("theme_set",{theme:sel.value});applyTheme(sel.value)}
      catch(e){showToast("设置失败："+e)}
    });
    /* 顶栏按钮：一键在浅色 / 深色间切换（跟随系统时先落到当前实际主题的反色） */
    const tbtn=document.getElementById("themeToggleBtn");
    if(tbtn)tbtn.addEventListener("click",async()=>{
      const cur=effectiveTheme(document.documentElement.dataset.theme||"system");
      const next=cur==="dark"?"light":"dark";
      try{await invoke("theme_set",{theme:next});applyTheme(next)}
      catch(e){showToast("设置失败："+e)}
    });
    try{
      window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change",()=>{
        if((document.documentElement.dataset.theme||"system")==="system")applyTheme("system");
      });
    }catch(e){}
  }
  /* ---- 加密传输：开关即时生效（首次开启会生成证书）；显示本机证书指纹 ---- */
  async function refreshTls(){
    try{
      const t=await invoke("tls_info");
      const sw=document.getElementById("setTls");if(sw)sw.classList.toggle("on",!!t.enabled);
      const fp=document.getElementById("tlsFp");
      if(fp)fp.textContent=t.enabled?"本机证书指纹："+String(t.fingerprint||"").replace(/(.{16})(?=.)/g,"$1 "):"";
    }catch(e){}
  }
  refreshTls();
  {
    const sw=document.getElementById("setTls");
    if(sw)sw.addEventListener("click",async()=>{
      const on=!sw.classList.contains("on");
      try{
        await invoke("tls_set",{enable:on});
        await refreshTls();
        showToast(on?"已开启加密传输，几秒内对其他人生效":"已关闭加密传输");
      }catch(e){showToast("设置失败："+e)}
    });
  }
  function renderTrustedPeers(){
    const box=document.getElementById("trustedPeers");if(!box)return;
    const chips=(recvPolicy.trusted||[]).map(id=>{
      const m=M(id)||{};
      return '<span style="display:inline-flex;align-items:center;gap:6px;padding:2px 10px;border:1px solid var(--border-strong);border-radius:999px;font-size:12px">'
        +esc(m.name||id.slice(0,12))
        +'<a href="javascript:void(0)" style="opacity:.55" title="取消信任" onclick="untrustPeer(\''+esc(id)+'\')">✕</a></span>';
    });
    box.innerHTML=chips.length?chips.join(""):'<span style="font-size:12px;color:var(--text-tertiary)">暂无。收到需确认的分发文件时，点「信任并接收」即可加入</span>';
  }
  window.toggleAutoRecv=async function(el){
    const on=!el.classList.contains("on");
    try{
      await invoke("recv_policy_set",{confirm:!on});
      recvPolicy.confirm=!on;
      el.classList.toggle("on",on);
      showToast(on?"已开启：分发的文件自动接收":"已关闭：分发的文件需点击接收，信任的设备仍自动接收");
    }catch(e){showToast("设置失败："+e)}
  };
  window.untrustPeer=async function(id){
    try{recvPolicy=await invoke("trusted_peer_set",{peerId:id,trusted:false});renderTrustedPeers()}catch(e){showToast("操作失败："+e)}
  };
  /* 需确认的分发文件：点「信任并接收」→ 对方进入信任列表并立即开始下载 */
  window.trustAndDownload=async function(peerId,fid,name){
    try{recvPolicy=await invoke("trusted_peer_set",{peerId,trusted:true});renderTrustedPeers()}catch(e){showToast("无法设为信任设备："+String(e&&e.message||e));return}
    downloadShared(peerId,fid,name);
  };
  {
    const sw=document.getElementById("setAutoRecv");
    if(sw)sw.classList.toggle("on",!recvPolicy.confirm);
  }
  renderTrustedPeers();

  /* ---- 8.5b AI 助手：模型地址 / API Key 本地配置 + 总结、润色、回复建议（绝不自动发送消息） ---- */
  let aiCfg={enabled:false,base_url:"",model:"",api_key:""};
  let aiRunning=false, aiLastText="", aiCandList=[];
  async function loadAiCfg(){
    try{aiCfg=await invoke("ai_config_get")||aiCfg}catch(e){}
    const sw=document.getElementById("setAiEnabled");if(sw)sw.classList.toggle("on",!!aiCfg.enabled);
    const b=document.getElementById("setAiBase");if(b)b.value=aiCfg.base_url||"";
    const m=document.getElementById("setAiModel");if(m)m.value=aiCfg.model||"";
    const k=document.getElementById("setAiKey");if(k)k.value=aiCfg.api_key||"";
  }
  loadAiCfg();
  function readAiInputs(){
    return {
      enabled:!!(document.getElementById("setAiEnabled")||{}).classList?.contains("on"),
      baseUrl:((document.getElementById("setAiBase")||{}).value||"").trim(),
      model:((document.getElementById("setAiModel")||{}).value||"").trim(),
      apiKey:((document.getElementById("setAiKey")||{}).value||"").trim(),
    };
  }
  window.saveAiConfig=async function(silent){
    try{
      const p=readAiInputs();
      aiCfg=await invoke("ai_config_set",{enabled:p.enabled,baseUrl:p.baseUrl,model:p.model,apiKey:p.apiKey});
      if(!silent)showToast("AI 模型配置已保存到本机");
      return true;
    }catch(e){if(!silent)showToast("保存失败："+e);return false}
  };
  (function(){
    const sw=document.getElementById("setAiEnabled");
    if(sw)sw.addEventListener("click",async()=>{
      sw.classList.toggle("on");
      await saveAiConfig(true);
      showToast(sw.classList.contains("on")?"AI 助手已启用":"AI 助手已停用");
    });
  })();
  window.testAiConfig=async function(){
    if(!(await saveAiConfig(true)))return;
    const btn=document.getElementById("btnAiTest"), out=document.getElementById("aiTestOut");
    if(btn){btn.disabled=true;btn.textContent="测试中…"}
    const t0=Date.now();
    try{
      const r=await invoke("ai_chat",{prompt:"请只回复四个字：连接正常",system:"你是模型接口连通性测试助手，严格按要求简短回复。"});
      const dt=((Date.now()-t0)/1000).toFixed(1);
      if(out){out.style.color="var(--ok,#16a34a)";out.textContent="✓ 连接成功（"+dt+"s）："+r}
      showToast("AI 模型连接成功");
    }catch(e){
      if(out){out.style.color="var(--danger,#dc2626)";out.textContent="连接失败："+e}
      showToast("AI 连接失败："+e);
    }finally{if(btn){btn.disabled=false;btn.textContent="测试连接"}}
  };
  window.openAiPanel=async function(){
    try{aiCfg=await invoke("ai_config_get")||aiCfg}catch(e){}
    if(!aiCfg.enabled){
      showToast("请先开启并配置 AI 模型接口");
      openModal("settingsModal");
      setTimeout(()=>{const el=document.getElementById("set-ai");if(el&&el.scrollIntoView)el.scrollIntoView({block:"start"})},80);
      return;
    }
    aiLastText="";aiCandList=[];
    document.getElementById("aiResult").textContent="选择一个功能生成结果：只发送选定的文字给模型，不会自动上传图片或文件。";
    document.getElementById("aiActionBar").innerHTML="";
    openModal("aiModal");
  };
  window.closeAiModal=function(){closeModal("aiModal")};
  window.aiFillInput=function(text){
    const t=String(text||"").trim();if(!t)return;
    const inp=document.getElementById("chatInput");
    if(!inp){showToast("未找到输入框");return}
    inp.value=t; inp.focus();
    closeModal("aiModal");
    showToast("已填入输入框，请确认后再点发送");
  };
  function aiRenderActions(mode){
    const bar=document.getElementById("aiActionBar");if(!bar)return;
    bar.innerHTML="";
    if(!aiLastText)return;
    const mk=(label,fn,primary)=>{
      const b=document.createElement("button");b.className=primary?"btn btn-primary btn-sm":"btn btn-secondary btn-sm";
      b.textContent=label;b.onclick=fn;bar.appendChild(b);
    };
    if(mode==="polish"){
      mk("替换到输入框",()=>window.aiFillInput(aiLastText),true);
    }else if(mode==="reply"&&aiCandList.length){
      aiCandList.slice(0,4).forEach((c,i)=>mk("填入候选 "+(i+1),()=>window.aiFillInput(c),i===0));
    }
    mk("复制结果",()=>{
      const ok=()=>showToast("已复制到剪贴板");
      if(navigator.clipboard&&navigator.clipboard.writeText)navigator.clipboard.writeText(aiLastText).then(ok,()=>fallbackCopy(aiLastText,ok));
      else fallbackCopy(aiLastText,ok);
    },mode!=="polish"&&!(mode==="reply"&&aiCandList.length));
  }
  window.aiRun=async function(kind){
    if(aiRunning)return;
    const out=document.getElementById("aiResult"), act=document.getElementById("aiActionBar");
    if(act)act.innerHTML="";
    let prompt="", system="";
    const s=activeSessionObj();
    const peerName=(s&&M(s.peer))?(M(s.peer).name):"对方";
    const fmtMsg=m=>{
      const who=m.from==="me"?"我":peerName;
      const body=m.text?m.text:(m.file?("["+(m.type==="voice"?"语音":m.type==="image"?"图片":"文件")+": "+(m.file.name||"")+"]"):"");
      return who+"："+body;
    };
    if(kind==="polish"){
      const draft=((document.getElementById("chatInput")||{}).value||"").trim();
      if(!draft){showToast("请先在输入框写一句草稿，再点 AI 润色");return}
      system="你是中文办公沟通润色助手。把用户的草稿改写得更清晰、礼貌、专业，保持原意，长度适中。只输出润色后的正文，不要解释，不要加引号。";
      prompt=draft;
    }else if(kind==="summary"){
      if(!s||!s.messages||!s.messages.length){showToast("当前会话还没有聊天记录可总结");return}
      const lines=s.messages.slice(-30).map(fmtMsg).filter(x=>x.replace(/^[^：]+：/,"").trim());
      if(!lines.length){showToast("当前会话没有可总结的文字内容");return}
      system="你是办公协作助手。请把聊天记录提炼为：1）关键结论（不超过 4 条）；2）待办事项（事项 / 负责人 / 时间，如提及）；3）需要跟进的风险或问题。只依据原文，不要编造。";
      prompt=lines.join("\n");
    }else{
      if(!s||!s.messages||!s.messages.length){showToast("请先进入一个已有对话的会话");return}
      const lines=s.messages.slice(-10).map(fmtMsg);
      system="你是聊天回复助手。根据对话上下文，站在「我」的立场给出 3 条简短自然、风格各异的回复。每条单独一行，格式严格为 1. ... / 2. ... / 3. ...，不要多余解释。";
      prompt=lines.join("\n");
    }
    aiRunning=true;
    if(out)out.textContent="正在请求模型生成，请稍候…（模型较慢时可能需要十几秒）";
    try{
      const r=await invoke("ai_chat",{prompt,system});
      aiLastText=r;
      if(out)out.textContent=r;
      if(kind==="reply"){
        aiCandList=String(r).split("\n").map(x=>x.trim().replace(/^\d+[.、)]\s*/,"").replace(/^[-*]\s*/,"")).filter(x=>x.length>1).slice(0,3);
      }else aiCandList=[];
      aiRenderActions(kind);
    }catch(e){
      if(out)out.textContent="调用失败："+e;
      showToast("AI 调用失败："+e);
    }finally{aiRunning=false}
  };

  /* ---- 8.5 安装与自启（各平台机制不同，后端 installer.rs 按平台实现；
          Windows：NSIS 安装版（安装位置、注册表自启与官方卸载）；
          macOS：复制 .app 到「应用程序」+ LaunchAgent 自启；Linux：仅 XDG 自启，无「安装」） ---- */
  window.installStateRefresh=async function(){
    try{
      const st=await invoke("get_install_state");
      window.__INSTALL_STATE__=st;
      const txt=$$("#installStateTxt")[0]||document.getElementById("installStateTxt");
      const btn=document.getElementById("btnInstallApp");
      const un=document.getElementById("btnUninstallApp");
      const sw=document.getElementById("setAutostart");
      // Windows 只提供 NSIS 安装版：隐藏绿色自复制「安装」按钮（保留「卸载」行）；
      // Linux 由 deb 安装包管理：隐藏「安装」「卸载」两行，只留开机自启。
      if(SELF_OS==="linux"){
        if(btn)btn.closest(".set-row").style.display="none";
        if(un)un.closest(".set-row").style.display="none";
      }else if(btn){
        btn.closest(".set-row").style.display="";
      }
      if(txt){
        if(st.installed){
          txt.textContent=st.nsis?"已安装（安装版）✓":"已安装 ✓";
          txt.title=st.install_path||"";
          txt.style.color="var(--ok, #16a34a)";
        }else{
          txt.textContent="未安装（当前为免安装运行）";
          txt.title=st.install_path||"";
          txt.style.color="";
        }
      }
      if(btn)btn.style.display=(SELF_OS==="windows"||st.installed)?"none":"";
      if(un)un.disabled=!st.installed;
      if(sw)sw.classList.toggle("on",!!st.autostart);
      const row=btn?btn.closest(".set-row"):(un?un.closest(".set-row"):null);
      const desc=row?row.querySelector(".s-desc"):null;
      if(desc){
        if(!desc.dataset.orig)desc.dataset.orig=desc.textContent;
        desc.textContent=(st.installed?"安装位置：":(desc.dataset.orig+"（预期位置）："))+(st.install_path||"");
      }
    }catch(e){}
  };
  window.doInstallApp=async function(){
    const btn=document.getElementById("btnInstallApp");
    if(btn){btn.disabled=true;btn.textContent="安装中…"}
    try{
      await invoke("install_app");
      showToast(IS_MAC?"已安装到「应用程序」文件夹":"安装完成，已创建桌面与开始菜单快捷方式");
    }catch(e){showToast("安装失败："+e)}
    if(btn){btn.disabled=false;btn.textContent="安装"}
    await window.installStateRefresh();
  };
  window.exitMassMode=function(){state.chatTab="msg";renderChat();if(typeof updateStatusbar==="function")updateStatusbar()};
  window.toggleMassNames=function(btn){
    const box=document.getElementById("massNameBox");if(!box)return;
    if(box.style.display!=="none"){box.style.display="none";if(btn)btn.textContent="展开收件人 ▾";return}
    const names=[...state.massSelected].map(id=>(M(id)||{name:id}).name);
    box.textContent=names.length?("已选："+names.join("、")):"暂未选择收件人（可在左侧勾选）";
    box.style.display="block";
    if(btn)btn.textContent="收起 ▾";
  };
  window.doUninstallApp=async function(){
    if(window.__INSTALL_STATE__&&window.__INSTALL_STATE__.nsis){
      if(!confirm("确定卸载 LanMate 安装版？将启动系统卸载向导并退出当前运行的程序。"))return;
      showToast("正在启动卸载向导，当前窗口即将退出…");
      try{await invoke("uninstall_app")}catch(e){showToast("卸载启动失败："+e)}
      return;
    }
    try{
      await invoke("uninstall_app");
      showToast(IS_MAC?"已移除开机自启与安装副本":"已卸载：快捷方式与开机自启已移除");
    }catch(e){showToast("卸载失败："+e)}
    await window.installStateRefresh();
  };
  window.toggleAutostart=async function(el){
    const enable=!el.classList.contains("on");
    try{
      await invoke("set_autostart",{enable});
      el.classList.toggle("on",enable);
      showToast(enable?"已开启开机自启":"已关闭开机自启");
    }catch(e){showToast("设置失败："+e)}
  };
  try{window.installStateRefresh()}catch(e){}

  /* ---- 8.6 应用自更新（局域网 NEEDUPD 拉取 / GitHub Releases / 自定义 latest.json 源） ----
     只有 Windows 能在应用内替换程序（下载 exe 后一键置换重启）；
     macOS / Linux 的安装包（.dmg / AppImage / deb）由浏览器下载后手动安装。 */
  window.__LAST_UPDATE_RES__=null;

  /* 与 core version_gt 同逻辑的语义化版本比较 */
  function verGt(a,b){
    const parse=s=>String(s||"").trim().replace(/^[vV]/,"").split(".").map(x=>parseInt(x,10)||0);
    const va=parse(a),vb=parse(b),n=Math.max(va.length,vb.length);
    for(let i=0;i<n;i++){
      const sa=va[i]||0,sb=vb[i]||0;
      if(sa!==sb)return sa>sb;
    }
    return false;
  }
  /* 是否当前平台的安装包（只提供安装版）：macOS 取同架构 .dmg；Linux 取同架构 .deb；Windows 走 -setup.exe 专用逻辑 */
  function isPlatformAsset(name){
    const n=String(name||"");
    const arm=/(aarch64|arm64)/i.test(n), intel=/(x64|x86_64|amd64)/i.test(n);
    if(SELF_OS==="macos")return /\.dmg$/i.test(n)&&(SELF_ARCH==="aarch64"?arm:intel);
    if(SELF_OS==="linux")return /\.deb$/i.test(n)&&(SELF_ARCH==="aarch64"?arm:intel);
    return false;
  }
  /* 自定义更新源 latest.json 里按平台区分安装包时使用的键
     （windows-x86_64 / macos-aarch64 / macos-x86_64 / linux-x86_64 / linux-aarch64） */
  function platformKey(){
    return SELF_OS+"-"+SELF_ARCH;
  }
  /* 邻居能否给本机提供程序包：同一系统，架构一致或对方未上报 */
  function samePlatform(p){
    return p.os===SELF_OS&&(!p.arch||p.arch===SELF_ARCH);
  }

  window.saveUpdateUrl=async function(){
    const inp=document.getElementById("setUpdateUrl");if(!inp)return;
    try{
      await invoke("set_update_url",{url:inp.value});
      showToast(inp.value.trim()?"更新源已保存":"更新源已清除");
    }catch(e){showToast("保存失败："+e)}
  };
  (async()=>{try{
    const u=await invoke("get_update_url");
    const inp=document.getElementById("setUpdateUrl");
    if(inp&&u)inp.value=u;
  }catch(e){}})();

  /* 检查更新：① 局域网邻居版本（始终可用）② GitHub Releases（5s 超时降级）③ 自定义源（优先级最高） */
  window.checkForUpdate=async function(){
    const txt=document.getElementById("updStateTxt");
    const btn=document.getElementById("btnCheckUpdate");
    const ctrl=document.getElementById("updCtrl");
    if(btn){btn.disabled=true;btn.textContent="检查中…"}
    if(txt)txt.textContent="正在检查更新…";
    const my=window.__SELF_INFO__.version;
    const res={latest:null,notes:"",url:"",sha:"",installerUrl:"",installerSha:"",lanPeers:[]};
    /* ① 局域网邻居（只看与本机同平台的：其它系统的程序包用不了） */
    try{
      const peers=await invoke("get_peers");
      (peers||[]).forEach(p=>{
        if(p.version&&verGt(p.version,my)&&samePlatform(p))res.lanPeers.push({id:p.id,name:p.user,ver:p.version});
      });
    }catch(e){}
    /* ② GitHub Releases：挑当前平台的安装包 */
    try{
      const ctl=new AbortController();const t=setTimeout(()=>ctl.abort(),5000);
      const r=await fetch("https://api.github.com/repos/macwx/LANMate/releases/latest",{signal:ctl.signal});
      clearTimeout(t);
      if(r.ok){
        const j=await r.json();
        const tag=String(j.tag_name||"").replace(/^v/,"");
        if(tag&&verGt(tag,my)){
          if(!res.latest||verGt(tag,res.latest)){
            res.latest=tag;res.notes=String(j.body||"").slice(0,300);res.sha="";
          }
          if(!res.url){
            const assets=j.assets||[];
            // Windows 不在 res.url 放任何免安装包或网页地址：Windows 一律走下方 -setup.exe 安装包升级
            const asset=SELF_OS==="windows"?null:assets.find(a=>isPlatformAsset(a.name));
            res.url=asset?asset.browser_download_url:"";
            if(asset&&asset.digest)res.sha=String(asset.digest).replace(/^sha256:/i,"").trim();
            const nsis=assets.find(a=>/-setup\.exe$/i.test(a.name||"")&&/(x64|x86_64)/i.test(a.name||""))
              ||assets.find(a=>/-setup\.exe$/i.test(a.name||""));
            if(nsis){
              res.installerUrl=nsis.browser_download_url||"";
              res.installerSha=nsis.digest?String(nsis.digest).replace(/^sha256:/i,"").trim():"";
            }
          }
        }
      }
    }catch(e){/* 无外网：静默降级，局域网渠道兜底 */}
    /* ③ 自定义更新源 latest.json（显式配置优先）。
       Windows 只取 installer_url / installer_sha256（NSIS 安装包），res.url 保持空串避免触发旧逻辑；
       macOS / Linux 从 platforms 按平台键取 .dmg / .deb 安装包地址 */
    try{
      const u=await invoke("get_update_url");
      if(u){
        const ctl2=new AbortController();const t2=setTimeout(()=>ctl2.abort(),5000);
        const r2=await fetch(u,{signal:ctl2.signal});
        clearTimeout(t2);
        if(r2.ok){
          const j2=await r2.json();
          if(j2&&j2.version&&verGt(j2.version,my)){
            const plat=(j2.platforms||{})[platformKey()];
            if(plat||SELF_OS==="windows"){
              res.latest=String(j2.version);res.notes=String(j2.notes||"").slice(0,300);
              res.url=SELF_OS==="windows"?"":String((plat&&plat.url)||j2.url||"");
              res.sha=SELF_OS==="windows"?"":String((plat&&plat.sha256)||j2.sha256||"");
              const inst=j2.installer_url||((j2.installer&&j2.installer.url)||"");
              if(inst){res.installerUrl=String(inst);res.installerSha=String(j2.installer_sha256||(j2.installer&&j2.installer.sha256)||"")}
            }
          }
        }
      }
    }catch(e){/* 自定义源不可达：静默 */}
    renderUpdateState(res);
    if(btn){btn.disabled=false;btn.textContent="检查更新"}
    return res;
  };
  function renderUpdateState(res){
    window.__LAST_UPDATE_RES__=res;
    const txt=document.getElementById("updStateTxt");
    const ctrl=document.getElementById("updCtrl");
    const my=window.__SELF_INFO__.version;
    if(!txt)return;
    if(!res.latest&&!res.lanPeers.length){
      txt.textContent="当前已是最新版本（"+my+"）";
      if(ctrl)ctrl.innerHTML='<button class="btn btn-secondary btn-sm" id="btnCheckUpdate" onclick="checkForUpdate()">检查更新</button>';
      return;
    }
    const IN_PLACE=SELF_OS==="windows";   // Windows 在应用内下载 NSIS 安装包被动覆盖升级并自动重启
    let s="";
    if(res.latest)s="发现新版本 "+res.latest+"（当前 "+my+"）"+(res.notes?"："+res.notes.split("\n")[0]:"");
    if(res.lanPeers.length){
      s+=(s?" · ":"")+"局域网内 "+res.lanPeers.map(p=>p.name+"（"+p.ver+"）").join("、")
        +" 已是新版本";
    }
    if(!IN_PLACE&&res.latest&&!res.url)s+="，请获取 "+(SELF_OS==="macos"?"macOS":"Linux")+" 版安装包";
    txt.textContent=s;
    if(ctrl){
      let h='<button class="btn btn-secondary btn-sm" id="btnCheckUpdate" onclick="checkForUpdate()">检查更新</button>';
      if(IN_PLACE){
        if(res.installerUrl)h='<button class="btn btn-primary btn-sm" id="btnNsisUpd" data-upd-dl="1" onclick="downloadNsisUpdate()">立即升级并重启</button>'+h;
      }else if(res.url){
        h+='<button class="btn btn-secondary btn-sm" onclick="openUpdateUrl()">下载 '+(/\.dmg$/i.test(res.url)?"macOS .dmg 安装包":"Linux .deb 安装包")+'</button>';
      }
      ctrl.innerHTML=h;
    }
  }
  window.openUpdateUrl=function(){
    const u=window.__LAST_UPDATE_RES__&&window.__LAST_UPDATE_RES__.url;
    if(!u){showToast("未配置下载地址");return}
    invoke("open_url",{url:u}).catch(e=>showToast("打开失败："+e));
  };
  let updBusy=false,updBtn=null,updBtnOrig="";
  listen("update-download-progress",ev=>{
    if(updBtn){
      const mb=(((ev.payload&&ev.payload.received)||0)/1048576).toFixed(1);
      updBtn.textContent="下载中 "+mb+" MB…";
    }
  });
  async function downloadUpdatePkg(url,name,sha,btnId){
    if(updBusy){showToast("已有更新包正在下载");return null}
    updBusy=true;
    updBtn=document.getElementById(btnId);
    if(updBtn){updBtnOrig=updBtn.textContent;updBtn.disabled=true;updBtn.textContent="准备下载…"}
    showToast("正在后台下载更新包，完成后将自动安装重启…");
    try{
      const p=await invoke("download_url_to_file",{url,name,expectSha256:sha||null});
      if(updBtn)updBtn.textContent="正在重启安装…";
      return p;
    }catch(e){
      showToast("下载更新包失败："+e);
      if(updBtn){updBtn.disabled=false;updBtn.textContent=updBtnOrig||"重试下载"}
      return null;
    }finally{
      updBusy=false;
      if(updBtn)updBtn.disabled=false;
      updBtn=null;
    }
  }
    window.downloadNsisUpdate=async function(){
    const r=window.__LAST_UPDATE_RES__||{};
    if(!r.installerUrl){showToast("没有可用的安装包下载地址");return}
    const fname=(r.installerUrl.split("/").pop()||"LanMate-setup.exe").split("?")[0];
    const p=await downloadUpdatePkg(r.installerUrl,fname,r.installerSha,"btnNsisUpd");
    if(!p)return;
    showBanner("正在自动覆盖升级","新版本已通过 SHA-256 校验，安装器将关闭当前程序、覆盖安装并自动重启","success",null);
    invoke("apply_nsis_update",{installerPath:p,expectSha256:r.installerSha||null}).catch(e=>{
      showToast("启动安装包升级失败："+e);
      renderUpdateState(r);
    });
  };

/* ---- 8.7 更新提醒（启动后台检查 + 邻居新版本横幅；每版本每天最多一次） ---- */
  function updNotifyOnce(keyPrefix,title,body){
    const today=new Date().toDateString();
    try{
      if(localStorage.getItem(keyPrefix)===today)return false;
      localStorage.setItem(keyPrefix,today);
    }catch(e){return false}
    showBanner(title,body,"brand",()=>openModal("settingsModal"));
    return true;
  }
  function lanUpdateNotify(){
    if(!window.__SELF_INFO__||window.__SELF_INFO__.version==="?")return;
    const my=window.__SELF_INFO__.version;
    const newer=MACHINES.find(m=>m.version&&verGt(m.version,my));
    if(newer)updNotifyOnce("upd-lan-"+newer.version,
      "发现新版本 "+newer.version,
      "局域网内 "+newer.name+" 正在运行新版本，可在 设置→关于 获取更新");
  }
  /* 自更新完成后首次启动：提示更新结果 */
  if(window.__SELF_UPDATED__||(window.__SELF_INFO__&&window.__SELF_INFO__.self_updated)){
    setTimeout(()=>showToast("已更新到 "+window.__SELF_INFO__.version+" ✓"),1200);
  }
  /* 启动 60 秒后后台静默检查（GitHub/自定义源 + 当前在线邻居），不打扰；
     E2E 无头模式跳过（无外网时 fetch 白白挂起，且避免与执行器断言抢渲染） */
  if(!window.__E2E_STEPS__){
    setTimeout(async()=>{
      try{
        const res=await window.checkForUpdate();
        if(res.latest&&!res.lanPeers.length)
          updNotifyOnce("upd-gh-"+res.latest,"发现新版本 "+res.latest,
            "可在 设置→关于 查看更新说明并下载（内网用户可从运行新版本的邻居获取）");
      }catch(e){}
    },60000);
  }

  /* ---- 软件部署：把安装包推到对方电脑；对方开启「允许远程部署」才自动接收，是否自动运行由对方决定 ---- */
  const DEPLOY={pkg:null,targets:new Set(),rows:[]};
  const PENDING_DEPLOY={};          // 接收方：fid -> {from, fid, name, args}
  const PENDING_DEPLOY_PATH={};     // 接收方：本地路径 -> 同上（安装结束后据此回报）
  function deployRenderTargets(){
    const box=document.getElementById("deployTargets");if(!box)return;
    const list=MACHINES.filter(m=>m.online);
    if(!list.length){box.innerHTML='<span style="color:var(--text-tertiary)">没有在线设备</span>';return}
    box.innerHTML=list.map(m=>'<label class="rcpt-item" style="display:flex;align-items:center;gap:8px;padding:4px 0;cursor:pointer">'
      +'<input type="checkbox" class="deploy-one" data-id="'+esc(m.id)+'" '+(DEPLOY.targets.has(m.id)?"checked":"")+'>'
      +'<span class="avatar sm" style="background:'+avColor(m.name)+'">'+esc((m.name||"?").charAt(0))+'</span>'
      +'<span>'+esc(m.name)+'</span><span style="color:var(--text-tertiary);font-size:12px">'+esc(m.host||"")+'</span></label>').join("");
    box.querySelectorAll(".deploy-one").forEach(c=>c.addEventListener("change",()=>{
      c.checked?DEPLOY.targets.add(c.dataset.id):DEPLOY.targets.delete(c.dataset.id);
    }));
  }
  window.openDeployForPeer=function(mid){
    if(mid)DEPLOY.targets.add(mid);
    showPage("deploy");
    deployRenderTargets();
    showToast("已勾选部署目标，请选择要推送的安装包");
  };
  const DEPLOY_STATE={sending:["发送中",""],sent:["已发出，等待对方接收","brand"],ok:["已安装","ok"],saved:["对方已保存，未自动运行",""],fail:["失败","danger"]};
  function deployRenderRows(){
    const box=document.getElementById("deployRows");if(!box)return;
    if(!DEPLOY.rows.length){box.innerHTML="还没有部署任务";return}
    box.innerHTML=DEPLOY.rows.map(r=>{const st=DEPLOY_STATE[r.state]||[r.state,""];
      return '<div class="transfer-item" style="display:flex;align-items:center;gap:10px;padding:8px 0;border-top:1px solid var(--border-default)">'
        +'<span style="flex:1">'+esc(r.name)+'</span>'
        +'<span class="tag '+(st[1]||"")+'">'+esc(st[0])+(r.msg?" · "+esc(r.msg):"")+'</span></div>'}).join("");
  }
  window.deployPick=async function(){
    try{
      const p=await dlg.open({multiple:false,title:"选择安装包",filters:[{name:"安装包",extensions:["exe","msi"]}]});
      if(!p)return;
      const r=await invoke("offer_add",{path:p});
      DEPLOY.pkg={fid:r.id,name:r.name,size:r.size};
      const el=document.getElementById("deployPkg");
      if(el)el.innerHTML='<b>'+esc(r.name)+'</b> · '+fmtSize(r.size);
    }catch(e){showToast("选择安装包失败："+e)}
  };
  window.deployRun=async function(){
    if(!DEPLOY.pkg){showToast("请先选择安装包");return}
    const ids=[...DEPLOY.targets];
    if(!ids.length){showToast("请先勾选目标电脑");return}
    const args=(document.getElementById("deployArgs")||{}).value||"";
    DEPLOY.rows=ids.map(id=>({id,name:(M(id)||{}).name||id,state:"sending",msg:""}));
    deployRenderRows();
    const text="DEPLOY|"+DEPLOY.pkg.fid+"|"+DEPLOY.pkg.name+"|"+DEPLOY.pkg.size+"|"+args.trim();
    for(const r of DEPLOY.rows){
      try{
        const res=await invoke("send_chat",{peerId:r.id,text});
        if(res&&res.ok){r.state="sent";r.msg=""}else{r.state="fail";r.msg=(res&&res.error)||"发送失败"}
      }catch(e){r.state="fail";r.msg=String(e&&e.message||e)}
      deployRenderRows();
    }
  };
  /* 发送方：对方处理完会回 DEPLOY-RESULT|fid|状态|说明 */
  listen("deploy-result",ev=>{
    const c=ev.payload||{};
    const parts=String(c.text||"").split("|");
    const fid=parts[1],status=parts[2],msg=parts.slice(3).join("|");
    const row=DEPLOY.rows.find(r=>r.id===c.from&&DEPLOY.pkg&&DEPLOY.pkg.fid===fid);
    if(!row)return;
    row.state=(status==="ok"||status==="saved")?status:"fail";
    row.msg=msg||"";
    deployRenderRows();
    const m=M(c.from)||{};
    if(status==="ok")showBanner("部署完成",m.name+" 已安装「"+(DEPLOY.pkg?DEPLOY.pkg.name:"")+"」","success",null);
  });
  /* 接收方：收到部署请求 */
  function deployResult(p,status,msg){
    invoke("send_chat",{peerId:p.from,text:"DEPLOY-RESULT|"+p.fid+"|"+status+"|"+(msg||"")}).catch(()=>{});
  }
  function currentDeployMode(){
    return recvPolicy.deploy_mode||(recvPolicy.allow_deploy?(recvPolicy.deploy_execute?"always":"ask"):"off");
  }
  const PENDING_DEPLOY_ASK={};   // fid -> {from,from_name,fid,name,size,args}
  function syncDeployAskPill(){
    const n=Object.keys(PENDING_DEPLOY_ASK).length;
    let pill=document.getElementById("deployAskPill");
    if(!n){if(pill)pill.remove();return}
    if(!pill){
      pill=document.createElement("button");
      pill.id="deployAskPill";
      pill.type="button";
      pill.style.cssText="position:fixed;right:22px;bottom:56px;z-index:950;padding:9px 16px;border-radius:22px;border:1px solid var(--brand-500,#f3c9a6);background:var(--brand-600,#e58a3c);color:#fff;font-size:13px;font-weight:600;cursor:pointer;box-shadow:0 6px 20px rgba(0,0,0,.2)";
      pill.onclick=()=>{const k=Object.keys(PENDING_DEPLOY_ASK)[0];if(k)openDeployAsk(k)};
      document.body.appendChild(pill);
    }
    pill.textContent="⚠ 待确认部署 "+n+" 项（点击处理）";
  }
  window.openDeployAsk=function(fid){
    const item=PENDING_DEPLOY_ASK[fid];
    if(!item)return;
    window.__CURRENT_DEPLOY_ASK__=fid;
    const body=document.getElementById("deployAskBody");
    if(body)body.innerHTML='<div style="font-size:13px;line-height:1.7">'
      +'<div><b>'+esc(item.from_name||"对方")+'</b> 请求向本机部署软件：</div>'
      +'<div style="margin:10px 0;padding:10px 12px;border:1px solid var(--border-default);border-radius:8px;background:var(--bg-app)">'
      +'<div><b>'+esc(item.name)+'</b> <span style="color:var(--text-tertiary);font-size:12px">'+fmtSize(item.size)+'</span></div>'
      +(item.args?'<div style="margin-top:4px;font-size:12px;color:var(--text-secondary)">运行参数：<code>'+esc(item.args)+'</code></div>':"")
      +'</div>'
      +'<div style="font-size:12px;color:var(--text-tertiary)">发送方身份已验证。「允许并安装」将下载并运行安装程序；「仅保存文件」只下载到接收目录，不会自动运行。</div></div>';
    syncDeployAskPill();
    openModal("deployAskModal");
  };
  window.deployAskChoice=function(act){
    if(act==="minimize"){
      closeModal("deployAskModal");
      syncDeployAskPill();
      if(Object.keys(PENDING_DEPLOY_ASK).length)showToast("已收起部署确认，可点右下角橙色入口随时重新打开");
      return;
    }
    const fid=window.__CURRENT_DEPLOY_ASK__;
    const item=PENDING_DEPLOY_ASK[fid];
    closeModal("deployAskModal");
    if(!item){syncDeployAskPill();return}
    delete PENDING_DEPLOY_ASK[fid];
    syncDeployAskPill();
    if(act==="reject"){
      deployResult(item,"fail","对方拒绝本次部署");
      showToast("已拒绝「"+item.name+"」的部署请求");
    }else if(act==="install"){
      PENDING_DEPLOY[fid]={from:item.from,fid,name:item.name,args:item.args,forceRun:true};
      showBanner("正在接收部署","「"+item.name+"」下载完成后将自动运行安装","brand",null);
      startDownload(item.from,fid,item.name,true);
    }else if(act==="save"){
      PENDING_DEPLOY[fid]={from:item.from,fid,name:item.name,args:item.args,forceRun:false};
      startDownload(item.from,fid,item.name,true);
      showToast("开始下载「"+item.name+"」，完成后仅保存到接收目录");
    }
  };
  listen("deploy-inbound",ev=>{
    const c=ev.payload||{};
    const parts=String(c.text||"").split("|");
    const fid=parts[1],name=parts[2],size=+parts[3]||0,args=parts[4]||"";
    if(!fid||!name)return;
    const who=c.from_name||"对方";
    const mode=currentDeployMode();
    /* 关闭远程部署，或发送方身份没有经过验证（旧版本 / 被冒充）：都当作普通文件通知，绝不自动运行 */
    if(mode==="off"||!c.verified){
      const s=ensureSession(c.from);
      s.messages.push({from:"peer",type:"file",time:nowTime(),file:{name,size:fmtSize(size),fid,dir:"in",state:"shared",peerId:c.from}});
      s.unread=(s.unread||0)+1;updateStatusbar();
      showBanner(who+" 发来安装包","「"+name+"」— "+(c.verified?"本机已关闭远程部署，按普通文件处理":"对方身份未经验证（版本过旧或身份可疑），不会自动部署")+"，点击前往聊天后可手动下载","warn",()=>openChatWith(c.from));
      if(state.page==="chat")renderChat();
      return;
    }
    if(mode==="always"){
      PENDING_DEPLOY[fid]={from:c.from,fid,name,args,forceRun:true};
      showBanner("正在自动接收部署包","「"+name+"」来自 "+who+"（已设为自动安装）","brand",null);
      startDownload(c.from,fid,name,true);
      return;
    }
    /* ask：每次询问用户（弹窗 + 可最小化后从右下角常驻入口重新打开） */
    PENDING_DEPLOY_ASK[fid]={from:c.from,from_name:who,fid,name,size,args};
    openDeployAsk(fid);
  });
  /* 接收方：部署包下载完成 → 按本次选择决定是否运行 */
  listen("download-done",ev=>{
    const d=ev.payload||{};
    const p=PENDING_DEPLOY[d.id];
    if(!p)return;
    delete PENDING_DEPLOY[d.id];
    if(!d.ok||!d.path){deployResult(p,"fail","下载失败："+(d.error||""));return}
    const canRun=!!p.forceRun&&SELF_OS==="windows"&&/\.(exe|msi)$/i.test(p.name||"");
    if(!canRun){deployResult(p,"saved","已保存到接收目录，未自动运行");showToast("部署包「"+p.name+"」已保存到接收目录");return}
    PENDING_DEPLOY_PATH[d.path]=p;
    invoke("deploy_run",{path:d.path,args:p.args}).catch(e=>{delete PENDING_DEPLOY_PATH[d.path];deployResult(p,"fail",String(e&&e.message||e))});
  });
  listen("deploy-finished",ev=>{
    const d=ev.payload||{};
    const p=PENDING_DEPLOY_PATH[d.path];
    if(!p)return;
    delete PENDING_DEPLOY_PATH[d.path];
    deployResult(p,d.ok?"ok":"fail",d.msg||"");
    showToast(d.ok?"「"+(d.name||"")+"」安装完成":"安装程序异常退出："+(d.msg||""));
  });
  deployRenderTargets();

  /* ---- 9. 工具箱：网段扫描 / 网络诊断 / 常用目录（真实实现，覆盖原型演示） ---- */
  let scanRunning=false;
  listen("scan-progress",ev=>{
    const d=ev.payload||{};
    const pct=d.total?Math.round(d.done/d.total*100):0;
    const bar=$("#scanBar"),fill=$("#scanBarFill");
    if(bar)bar.style.display="";
    if(fill)fill.style.width=pct+"%";
    const meta=$("#scanMeta");
    if(meta)meta.textContent="扫描中 "+d.done+" / "+d.total;
  });
  window.renderTools=function(){
    const t=state.toolsTab||"scan";
    $$("#toolsTabs button").forEach(b=>b.classList.toggle("active",b.dataset.ttab===t));
    $("#toolsScan").style.display=t==="scan"?"":"none";
    $("#toolsNetdiag").style.display=t==="netdiag"?"":"none";
    $("#toolsWol").style.display=t==="wol"?"":"none";
    $("#toolsArp").style.display=t==="arp"?"":"none";
    $("#toolsPingmon").style.display=t==="pingmon"?"":"none";
    if(t==="wol")wolHistoryRender();
    if(t==="arp")arpRefresh();
  };
  window.renderScanResults=function(rows){
    const box=$("#scanResults");if(!box)return;
    if(!rows||!rows.length){box.innerHTML='<div class="empty-state"><span class="cat">🔍</span>未发现存活主机（或当前网络禁用了 TCP 探测）</div>';return}
    box.innerHTML=`<table class="table"><thead><tr><th>IP 地址</th><th>主机名</th><th>LanMate</th><th>开放端口</th><th class="num">延迟</th></tr></thead><tbody>
    ${rows.map(r=>`<tr class="hoverable">
      <td class="mono">${esc(r.ip)}${selfInfo&&r.ip===selfInfo.addr?' <span class="tag brand">本机</span>':""}</td>
      <td class="mono">${r.name?esc(r.name):'<span style="color:var(--text-tertiary)">—</span>'}</td>
      <td>${r.lanmate?'<span class="tag ok">✓ 在线</span>':'<span class="tag gray">—</span>'}</td>
      <td class="mono">${r.ports.join(" / ")}</td>
      <td class="num">${r.ms} ms</td></tr>`).join("")}
    </tbody></table>`;
  };
  window.startSubnetScan=async function(){
    if(scanRunning){showToast("正在扫描中，请稍候");return}
    scanRunning=true;
    const btn=$("#btnSubnetScan");
    btn.disabled=true;btn.textContent="扫描中…";
    const bar=$("#scanBar"),fill=$("#scanBarFill");
    if(bar)bar.style.display="";
    if(fill)fill.style.width="0%";
    const meta=$("#scanMeta");if(meta)meta.textContent="准备扫描…";
    try{
      const rows=await invoke("scan_subnet");
      renderScanResults(rows);
      const lm=rows.filter(r=>r.lanmate).length;
      if(meta)meta.textContent="完成：发现 "+rows.length+" 台存活主机，其中 "+lm+" 台运行LanMate";
      showToast("扫描完成：发现 "+rows.length+" 台存活主机");
    }catch(e){
      if(meta)meta.textContent="";
      showToast("扫描失败："+e);
    }
    if(bar)bar.style.display="none";
    btn.disabled=false;btn.textContent="扫描我的网段（/24）";
    scanRunning=false;
  };
  let ndBusy=false;
  function ndGuard(){
    if(ndBusy){showToast("上一个诊断还在执行，请稍候");return false}
    const h=$("#ndHost");
    if(!h||!h.value.trim()){showToast("请先输入目标 IP 或主机名");return false}
    return true;
  }
  /* 路由追踪逐行输出（nettool-line 事件，全局只挂一次） */
  listen("nettool-line",ev=>{
    const d=ev.payload||{};
    if(d.kind!=="tracert")return;
    const out=$("#ndOutput");
    if(out&&ndBusy&&/^正在追踪/.test(out.textContent))out.textContent+="\n"+d.line;
  });
  window.ndPing=async function(){
    if(!ndGuard())return;
    ndBusy=true;const host=$("#ndHost").value.trim();
    const out=$("#ndOutput");
    out.textContent="正在 Ping "+host+" …";
    try{out.textContent=await invoke("net_ping",{host})}
    catch(e){out.textContent="Ping 失败："+e}
    ndBusy=false;
  };
  window.ndTracert=async function(){
    if(!ndGuard())return;
    ndBusy=true;const host=$("#ndHost").value.trim();
    const out=$("#ndOutput");
    out.textContent="正在追踪到 "+host+" 的路由…";
    try{out.textContent=await invoke("net_tracert",{host})}
    catch(e){out.textContent+="\n追踪失败："+e}
    ndBusy=false;
  };
  window.ndPortCheck=async function(){
    if(!ndGuard())return;
    const port=parseInt($("#ndPort").value,10);
    if(!port||port<1||port>65535){showToast("端口必须是 1-65535 的数字");return}
    ndBusy=true;const host=$("#ndHost").value.trim();
    const out=$("#ndOutput");
    out.textContent="正在探测 "+host+":"+port+" …";
    try{
      const ok=await invoke("net_port_check",{host,port});
      out.textContent="探测结果："+host+":"+port+(ok?" ✅ 端口开放（可连通）":" ❌ 端口关闭或不可达");
    }catch(e){out.textContent="探测失败："+e}
    ndBusy=false;
  };
  /* ---- 9b. 远程唤醒（WoL magic packet，历史记录存 localStorage） ---- */
  function wolHistGet(){
    try{return JSON.parse(localStorage.getItem("wol_history")||"[]")}catch(_){return []}
  }
  function wolHistPush(mac){
    const h=wolHistGet().filter(m=>m!==mac);
    h.unshift(mac);
    try{localStorage.setItem("wol_history",JSON.stringify(h.slice(0,12)))}catch(_){}
  }
  window.wolHistoryRender=function(){
    const box=$("#wolHistory");if(!box)return;
    const h=wolHistGet();
    box.innerHTML=h.length?h.map(m=>`<div class="dir-item">
      <span style="font-size:16px">⚡</span>
      <span class="mono">${esc(m)}</span>
      <button class="btn btn-secondary btn-sm" onclick="wolSendMac('${esc(m)}')">唤醒</button>
    </div>`).join(""):'<div class="empty-state"><span class="cat">⚡</span>尚未发送过唤醒；最近使用过的 MAC 会显示在这里</div>';
  };
  window.wolSendMac=async function(mac){
    const msg=$("#wolMsg");
    try{
      await invoke("wol_send",{mac});
      wolHistPush(mac);
      if(msg)msg.innerHTML='<span style="color:var(--ok,#22c55e)">✅ 唤醒包已发送到 '+esc(mac)+'（UDP 广播）</span>';
      wolHistoryRender();
      showToast("唤醒包已发送");
    }catch(e){
      if(msg)msg.innerHTML='<span style="color:#ef4444">❌ 发送失败：'+esc(String(e))+'</span>';
      showToast("唤醒包发送失败："+e);
    }
  };
  window.wolSend=async function(){
    const inp=$("#wolMac");
    const mac=((inp&&inp.value)||"").trim();
    if(!mac){showToast("请输入目标网卡 MAC 地址");return}
    const btn=$("#btnWolSend");
    if(btn){btn.disabled=true;btn.textContent="发送中…"}
    await wolSendMac(mac);
    if(btn){btn.disabled=false;btn.textContent="发送唤醒"}
  };

  /* ---- 9c. ARP 邻居表（厂商识别 + 一键唤醒） ---- */
  window.arpRefresh=async function(){
    const box=$("#arpList");
    if(!box)return;
    box.innerHTML='<div class="empty-state">读取本机 ARP 表…</div>';
    try{
      const rows=await invoke("arp_table");
      if(!rows.length){
        box.innerHTML='<div class="empty-state"><span class="cat">📇</span>ARP 表为空（刚开机或刚换网络属正常）——先 ping 一下网关或跑一次网段扫描，再回来刷新</div>';
        return;
      }
      box.innerHTML=`<table class="table"><thead><tr><th>IP 地址</th><th>MAC 地址</th><th>主机名</th><th>厂商</th><th>类型</th><th></th></tr></thead><tbody>
      ${rows.map(r=>`<tr class="hoverable">
        <td class="mono">${esc(r.ip)}</td>
        <td class="mono">${esc(r.mac)}</td>
        <td class="mono">${r.name?esc(r.name):'<span style="color:var(--text-tertiary)">—</span>'}</td>
        <td>${r.vendor?esc(r.vendor):'<span class="tag gray">未识别</span>'}</td>
        <td>${r.dynamic?'动态':'<span class="tag gray">静态</span>'}</td>
        <td><button class="btn btn-secondary btn-sm" onclick="showPage('tools');state.toolsTab='wol';renderTools();wolSendMac('${esc(r.mac)}')">唤醒</button></td>
      </tr>`).join("")}
      </tbody></table>`;
    }catch(e){
      box.innerHTML='<div class="empty-state">读取失败：'+esc(String(e))+'</div>';
    }
  };

  /* ---- 9d. Ping 持续监控（每 2 秒采样，最近 60 点 sparkline） ---- */
  const pm={running:false,host:"",timer:null,data:[],sent:0,lost:0,failStreak:0};
  function pmStats(){
    const ok=pm.data.filter(p=>p!=null);
    const min=ok.length?Math.min(...ok):null;
    const max=ok.length?Math.max(...ok):null;
    const avg=ok.length?Math.round(ok.reduce((a,b)=>a+b,0)/ok.length):null;
    const set=(id,v)=>{const el=$(id);if(el)el.textContent=v==null?"—":v};
    set("#pmNow",pm.data.length?pm.data[pm.data.length-1]:null);
    set("#pmMinMax",ok.length?(min+" / "+avg+" / "+max):null);
    const sent=$("#pmSent"),lost=$("#pmLost"),pct=$("#pmLossPct");
    if(sent)sent.textContent=pm.sent;
    if(lost)lost.textContent=pm.lost;
    if(pct)pct.textContent=pm.sent?Math.round(pm.lost/pm.sent*100):0;
  }
  function pmDraw(){
    const c=$("#pmChart");if(!c)return;
    const ctx=c.getContext("2d");
    ctx.clearRect(0,0,c.width,c.height);
    const N=60,pts=pm.data.slice(-N);
    if(!pts.length)return;
    const peak=Math.max(50,...pts.filter(p=>p!=null).map(p=>p*1.3));
    const W=c.width-20,H=c.height-20;
    /* 失败点标红竖线 */
    pts.forEach((p,i)=>{
      const x=10+i*(W/(N-1));
      if(p==null){ctx.fillStyle="#ef4444";ctx.fillRect(x-1,10,3,H)}
    });
    const okIdx=pts.map((p,i)=>p!=null?i:-1).filter(i=>i>=0);
    if(okIdx.length>1){
      ctx.strokeStyle="#3b82f6";ctx.lineWidth=1.5;ctx.beginPath();
      okIdx.forEach((i,k)=>{
        const x=10+i*(W/(N-1)),y=10+H-(pts[i]/peak)*H;
        k?ctx.lineTo(x,y):ctx.moveTo(x,y);
      });
      ctx.stroke();
    }
    ctx.fillStyle="#94a3b8";ctx.font="11px monospace";
    ctx.fillText(peak+"ms",c.width-52,16);
    ctx.fillText("0ms",4,c.height-4);
  }
  async function pmTick(){
    if(!pm.running)return;
    pm.sent++;
    let ms=null;
    try{ms=await invoke("ping_once",{host:pm.host})}catch(_){}
    if(ms==null){pm.lost++;pm.failStreak++}else{pm.failStreak=0}
    pm.data.push(ms);
    if(pm.data.length>60)pm.data.shift();
    const dot=$("#pmDot");
    if(dot){
      if(pm.failStreak>=3)dot.style.background="#ef4444";
      else if(ms==null)dot.style.background="#f59e0b";
      else dot.style.background="#22c55e";
    }
    pmStats();pmDraw();
  }
  window.pmToggle=function(){
    const inp=$("#pmHost"),btn=$("#btnPmToggle");
    if(pm.running){
      pm.running=false;
      if(pm.timer)clearInterval(pm.timer);
      if(btn)btn.textContent="开始监控";
      showToast("监控已停止");
      return;
    }
    const h=((inp&&inp.value)||"").trim();
    if(!h){showToast("请先输入监控目标 IP");return}
    pm.host=h;pm.running=true;pm.failStreak=0;
    if(btn)btn.textContent="停止监控";
    pmTick();
    pm.timer=setInterval(pmTick,2000);
  };
  window.pmClear=function(){
    pm.data=[];pm.sent=0;pm.lost=0;
    pmStats();
    const c=$("#pmChart");
    if(c){const ctx=c.getContext("2d");ctx.clearRect(0,0,c.width,c.height)}
  };
  /* 离开页面时停止监控，避免后台空转 */
  document.addEventListener("click",()=>{
    const page=$("#page-tools");
    if(page&&page.style.display==="none"&&pm.running){
      pm.running=false;
      if(pm.timer)clearInterval(pm.timer);
      const btn=$("#btnPmToggle");if(btn)btn.textContent="开始监控";
    }
  },true);

  /* ---- 10. 便签（本机速记，notes.json 持久化） ---- */
  window.renderNotes=async function(){
    const notes=await invoke("note_list").catch(()=>[]);
    const box=$("#notesList");if(!box)return;
    box.innerHTML=notes.length?notes.map(n=>`<div class="note-card">
      <div style="display:flex;align-items:center;gap:8px">
        <span class="note-time">${new Date(n.ts).toLocaleString("zh-CN",{hour12:false})}</span>
        <span style="flex:1"></span>
        <button class="btn btn-text btn-sm" onclick="noteCopy('${n.id}')">复制</button>
        <button class="btn btn-text btn-sm" onclick="noteDelete('${n.id}')">删除</button>
      </div>
      <div class="note-text">${esc(n.text)}</div>
    </div>`).join(""):'<div class="empty-state"><span class="cat">📝</span>暂无便签，在上方记下第一条吧</div>';
  };
  window.noteAdd=async function(){
    const ta=$("#noteInput");
    const t=((ta&&ta.value)||"").trim();
    if(!t){showToast("先写点内容再保存");return}
    try{
      await invoke("note_add",{text:t});
      if(ta)ta.value="";
      renderNotes();showToast("便签已保存");
    }catch(e){showToast("保存失败："+e)}
  };
  window.noteDelete=async function(id){
    try{await invoke("note_delete",{id});renderNotes()}
    catch(e){showToast("删除失败："+e)}
  };
  window.noteCopy=async function(id){
    const notes=await invoke("note_list").catch(()=>[]);
    const n=notes.find(x=>x.id===id);if(!n)return;
    if(navigator.clipboard)navigator.clipboard.writeText(n.text);
    showToast("已复制到剪贴板");
  };
  document.addEventListener("keydown",ev=>{
    if((ev.ctrlKey||ev.metaKey)&&ev.key==="Enter"&&state.page==="notes"
      &&document.activeElement&&document.activeElement.id==="noteInput"){
      ev.preventDefault();noteAdd();
    }
  });

  /* 大文件文件夹后台打包进度（节流 800ms 刷新常驻短横幅） */
  let lastZipBanner=0;
  listen("zip-progress",ev=>{
    const now=Date.now();
    if(now-lastZipBanner<800)return;
    lastZipBanner=now;
    const d=ev.payload||{};
    const pct=d.total_bytes?Math.min(100,Math.round(d.done_bytes/d.total_bytes*100)):0;
    showBanner("正在后台打包文件夹",fmtSize(d.done_bytes||0)+" / "+fmtSize(d.total_bytes||0)+"（"+pct+"%）· 已处理 "+(d.done_files||0)+"/"+(d.total_files||0)+" 个文件 · 仅打包不二次压缩","brand",null,false);
  });
  listen("single-instance-notice",ev=>{
    const m=(ev.payload&&ev.payload.message)||"";
    if(m)showToast(m);
  });

  /* 初始渲染 */
  renderMachines();renderChat();renderTransfers();renderFileStation();renderAssets();updateStatusbar();
})();
