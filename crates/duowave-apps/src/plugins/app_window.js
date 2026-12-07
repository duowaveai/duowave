(function(){
if(window.duowave)return;
var P=window.parent,n=0,waits={},hears=[],ctx=null,done;
var ready=new Promise(function(ok){done=ok});
function send(m){P.postMessage(m,'*')}
function ask(method,params){return new Promise(function(ok,no){var id=++n;waits[id]=[ok,no];send({jsonrpc:'2.0',id:id,method:method,params:params||{}})})}
function tell(method,params){send({jsonrpc:'2.0',method:method,params:params||{}})}
function take(c){
if(!c||typeof c!=='object')return;
ctx=Object.assign({},ctx||{},c);
var r=document.documentElement,v=c.styles&&c.styles.variables;
if(v)for(var k in v)if(v[k]!=null)r.style.setProperty(k,String(v[k]));
if(c.theme){r.setAttribute('data-theme',c.theme);r.style.colorScheme=c.theme}
if(c.locale)r.setAttribute('lang',c.locale);
duowave.context=ctx;
hears.slice().forEach(function(f){try{f(ctx)}catch(e){}});
}
window.addEventListener('message',function(e){
if(e.source!==P)return;
var m=e.data;
if(!m||m.jsonrpc!=='2.0')return;
if(m.method){
if(m.id!=null){
if(m.method==='ui/resource-teardown'||m.method==='ping')send({jsonrpc:'2.0',id:m.id,result:{}});
else send({jsonrpc:'2.0',id:m.id,error:{code:-32601,message:'Method not found'}});
}else if(m.method==='ui/notifications/host-context-changed')take(m.params);
return;
}
var w=waits[m.id];
if(!w)return;
delete waits[m.id];
if(m.error)w[1](new Error(m.error.message||'error'));else w[0](m.result);
});
function text(r){var c=(r&&r.content)||[],t='';for(var i=0;i<c.length;i++)if(c[i]&&c[i].type==='text')t+=c[i].text;return t}
var duowave={
ready:ready,
context:null,
call:function(name,args){
return ready.then(function(){return ask('tools/call',{name:name,arguments:args||{}})}).then(function(r){
var t=text(r);
if(r&&r.isError)throw new Error(t||'error');
if(r&&r.structuredContent!==undefined)return r.structuredContent;
try{return JSON.parse(t)}catch(e){return t}
});
},
on:function(what,f){
if(what!=='context'||typeof f!=='function')return function(){};
hears.push(f);
return function(){hears=hears.filter(function(g){return g!==f})};
},
fullscreen:function(on){
return ready.then(function(){return ask('ui/request-display-mode',{mode:on?'fullscreen':'inline'})}).then(function(r){return r&&r.mode});
}
};
window.duowave=duowave;
function size(){
var h=document.documentElement,b=document.body,before=h.style.height;
h.style.height='max-content';
var height=Math.ceil(h.getBoundingClientRect().height);
if(b&&height<3000){h.style.height='4000px';if(b.getBoundingClientRect().height>=3000)height=0}
h.style.height=before;
return{width:Math.ceil(window.innerWidth),height:height};
}
function start(){
ask('ui/initialize',{protocolVersion:'2026-01-26',appInfo:{name:"$APP$",version:"$VERSION$"},appCapabilities:{}}).then(function(r){
take((r&&r.hostContext)||{});
tell('ui/notifications/initialized');
done(ctx);
var last='';
function seen(){var s=size(),k=s.width+'x'+s.height;if(k!==last){last=k;tell('ui/notifications/size-changed',s)}}
if(window.ResizeObserver)new ResizeObserver(seen).observe(document.documentElement);
seen();
},function(){});
}
function go(){if(!window.DUOWAVE_OWN_BRIDGE)start()}
if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',go);else go();
})();
