/* Chart and format helpers for live backend data. */

export const $=s=>document.querySelector(s);
export function fmtMin(min){const h=Math.floor(min/60),m=Math.round(min%60);return h>0?`${h.toLocaleString("en-US")}h ${m}m`:`${m}m`;}
export function fmtPct(x){return x.toFixed(1)+"%";}
export function esc(s){return String(s).replace(/[&<>"']/g,c=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}[c]));}
export function fmtDT(iso){
  const d=new Date(iso);
  const days=["Sun","Mon","Tue","Wed","Thu","Fri","Sat"], mos=["Jan","Feb","Mar","Apr","May","Jun","Jul","Aug","Sep","Oct","Nov","Dec"];
  return `${days[d.getUTCDay()]}, ${String(d.getUTCDate()).padStart(2,"0")} ${mos[d.getUTCMonth()]} ${d.getUTCFullYear()} ${String(d.getUTCHours()).padStart(2,"0")}:${String(d.getUTCMinutes()).padStart(2,"0")}`;
}

/* Interval math. Returns ISO date strings relative to `todayISO`. */
export function periodRange(days, todayISO){
  const [y,m,d]=todayISO.split("-").map(Number); const end=Date.UTC(y,m-1,d);
  const start=end-(days-1)*86400000;
  const f=t=>{const x=new Date(t);return `${x.getUTCFullYear()}-${String(x.getUTCMonth()+1).padStart(2,"0")}-${String(x.getUTCDate()).padStart(2,"0")}`;};
  return [f(start),f(end)];
}
export function prevRange(days, todayISO){
  const [y,m,d]=todayISO.split("-").map(Number); const end=Date.UTC(y,m-1,d)-(days)*86400000;
  const start=end-(days-1)*86400000;
  const f=t=>{const x=new Date(t);return `${x.getUTCFullYear()}-${String(x.getUTCMonth()+1).padStart(2,"0")}-${String(x.getUTCDate()).padStart(2,"0")}`;};
  return [f(start),f(end)];
}
export function inRange(ev,[a,b]){const day=ev.startedAt.slice(0,10);return day>=a&&day<=b;}
export function sumMin(list){return list.reduce((a,e)=>a+e.minutes,0);}
export function group(list,key){const m=new Map();for(const e of list){const k=e[key];m.set(k,(m.get(k)||0)+e.minutes);}return [...m.entries()].sort((a,b)=>b[1]-a[1]);}
export function groupCount(list,key){const m=new Map();for(const e of list){const k=e[key];m.set(k,(m.get(e[key])||0)+1);}return [...m.entries()].sort((a,b)=>b[1]-a[1]);}
export function caption(days, todayISO){
  if(days===1)return `Today · ${humanDay(todayISO)}`;
  const [a,b]=periodRange(days, todayISO);
  const f=s=>{const[y,m,d]=s.split("-").map(Number);const mo=["Jan","Feb","Mar","Apr","May","Jun","Jul","Aug","Sep","Oct","Nov","Dec"][m-1];return `${d} ${mo}`;};
  return `Last ${days} days · ${f(a)} – ${f(b)}`;
}
function humanDay(iso){const[y,m,d]=iso.split("-").map(Number);const mo=["Jan","Feb","Mar","Apr","May","Jun","Jul","Aug","Sep","Oct","Nov","Dec"][m-1];return `${d} ${mo} ${y}`;}

/* Pagination */
export const PAGE_SIZE={projects:6,languages:5,editors:4,os:3,labels:6,categories:4};
export function pageSlice(card,rows,size){
  const s=size||PAGE_SIZE[card]||rows.length||1;
  const pages=Math.max(1,Math.ceil(rows.length/s));
  let p=(PAGE_STATE[card]||0); if(p>=pages)p=pages-1; if(p<0)p=0; PAGE_STATE[card]=p;
  return rows.slice(p*s,(p+1)*s);
}
export const PAGE_STATE={};
export function pagerHtml(card,total){
  const size=PAGE_SIZE[card]||total||1;
  const pages=Math.max(1,Math.ceil(total/size));
  const p=Math.min(PAGE_STATE[card]||0,pages-1);
  const from=total===0?0:p*size+1, to=Math.min(total,(p+1)*size);
  const chev=d=>`<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${d}"/></svg>`;
  return `<div class="mt-3 flex items-center justify-between gap-3 rounded-full border border-[#262626] bg-[#141414] py-[5px] pl-[14px] pr-[6px]"><span class="whitespace-nowrap font-mono text-[10.5px] uppercase tracking-[.07em] text-[#9A9A9A]">Top <b class="font-semibold text-white">${from}–${to}</b> of ${total}</span><span class="flex gap-1.5"><button type="button" class="grid h-7 w-7 place-items-center rounded-full border border-[#2E2E2E] bg-[#121212] p-0 text-white transition-opacity duration-[120ms] hover:border-white disabled:cursor-default disabled:opacity-[.32]" data-pager="${card}" data-dir="-1" aria-label="Previous ${card} page" ${p<=0?"disabled":""}>${chev("M14.5 5.5L8 12l6.5 6.5")}</button><button type="button" class="grid h-7 w-7 place-items-center rounded-full border border-[#2E2E2E] bg-[#121212] p-0 text-white transition-opacity duration-[120ms] hover:border-white disabled:cursor-default disabled:opacity-[.32]" data-pager="${card}" data-dir="1" aria-label="Next ${card} page" ${p>=pages-1?"disabled":""}>${chev("M9.5 5.5L16 12l-6.5 6.5")}</button></span></div>`;
}

const LANG_GREYS=["#FFFFFF","#A8A8A3","#6B6B6B","#3A3A3A","#1E1E1E"];
const ED_GREYS=["#FFFFFF","#9A9A9A","#5A5A5A","#2E2E2E"];

/* Projects card: responsive non-overlapping monochrome hero + ranked list. */
export function projectsMapSvg(rows,total){
  if(!rows||!rows.length)return `<div class="flex h-[140px] items-center justify-center rounded-[10px] border border-dashed border-[#2E2E2E] text-xs text-[#9A9A9A]">No project activity in this period.</div>`;
  const [heroName, heroMin] = rows[0];
  const heroPct = fmtPct(total ? heroMin / total * 100 : 0);
  const hero = `<div class="flex min-h-[108px] flex-col justify-between rounded-[10px] bg-white p-3.5 text-[#0A0A0A]" tabindex="0" data-tip="${esc(heroName + ': ' + fmtMin(heroMin) + ', ' + heroPct)}">
    <div class="min-w-0">
      <div class="truncate text-[13.5px] font-semibold leading-snug">${esc(heroName)}</div>
      <div class="mt-0.5 text-[11px] font-medium text-[#3A3A3A] tabular-nums">${fmtMin(heroMin)}</div>
    </div>
    <div class="mt-3 font-disp text-[22px] font-semibold leading-none tracking-[-.02em] tabular-nums">${heroPct}</div>
  </div>`;
  const rest = rows.slice(1);
  if (!rest.length) return hero;
  const maxRest = Math.max(1, ...rest.map(r => r[1]));
  const list = rest.map(([n, m], i) => {
    const fill = LANG_GREYS[(i + 1) % LANG_GREYS.length] || '#2E2E2E';
    const pct = fmtPct(total ? m / total * 100 : 0);
    const bw = Math.max(3, (m / maxRest) * 100).toFixed(1);
    return `<div class="flex items-center gap-3 py-[7px] [&:not(:first-child)]:border-t [&:not(:first-child)]:border-[#1F1F1F]" tabindex="0" data-tip="${esc(n + ': ' + fmtMin(m) + ', ' + pct)}">
      <span class="min-w-0 w-[38%] truncate text-[12.5px] font-medium text-white">${esc(n)}</span>
      <span class="relative h-[8px] flex-1 overflow-hidden rounded-full bg-[#1C1C1C]"><span class="absolute inset-y-0 left-0 rounded-full" style="width:${bw}%;background:${fill === '#1E1E1E' ? '#5A5A5A' : fill}"></span></span>
      <span class="shrink-0 whitespace-nowrap text-right text-[11.5px] font-semibold tabular-nums text-white">${fmtMin(m)}</span>
      <span class="w-[46px] shrink-0 whitespace-nowrap text-right text-[11px] tabular-nums text-[#9A9A9A]">${pct}</span>
    </div>`;
  }).join('');
  return `<div class="flex flex-col gap-3">${hero}<div>${list}</div></div>`;
}

/* Languages donut */
export function donutSvg(rows,total){
  const R=34,C=2*Math.PI*R; let off=0;
  const segs=rows.map(([n,m],i)=>{
    const frac=total?m/total:0; const dash=Math.max(0,frac*C-1.5);
    const seg=`<circle cx="55" cy="55" r="${R}" fill="none" stroke="${LANG_GREYS[i]||"#2E2E2E"}" stroke-width="15" stroke-dasharray="${dash.toFixed(2)} ${(C-dash).toFixed(2)}" stroke-dashoffset="${(-off).toFixed(2)}" transform="rotate(-90 55 55)"/>`;
    off+=frac*C; return seg;
  }).join("");
  const dh=Math.floor(total/60), dm=Math.round(total%60);
  return `<svg class="donut" width="142" height="142" viewBox="0 0 110 110" aria-hidden="true">${segs}<text x="55" y="54" text-anchor="middle" font-family="Inter Tight" font-size="17" font-weight="600" fill="#FFFFFF">${dh}h</text><text x="55" y="67" text-anchor="middle" font-family="Geist Mono" font-size="7.5" letter-spacing=".6" fill="#9A9A9A">${dm}M</text></svg>`;
}
export const langGreys=()=>LANG_GREYS;

/* Editors / OS card: responsive non-overlapping monochrome hero + ranked list. */
export function treemapSvg(rows,total){
  if(!rows||!rows.length)return `<div class="flex h-[118px] items-center justify-center rounded-[10px] border border-dashed border-[#2E2E2E] text-xs text-[#9A9A9A]">No activity in this period.</div>`;
  const [heroName, heroMin] = rows[0];
  const heroPct = fmtPct(total ? heroMin / total * 100 : 0);
  const hero = `<div class="flex items-center justify-between gap-3 rounded-[10px] bg-white px-3.5 py-3 text-[#0A0A0A]" tabindex="0" data-tip="${esc(heroName + ': ' + fmtMin(heroMin) + ', ' + heroPct)}">
    <div class="min-w-0">
      <div class="truncate text-[13px] font-semibold leading-snug">${esc(heroName)}</div>
      <div class="mt-0.5 text-[11px] font-medium text-[#3A3A3A] tabular-nums">${fmtMin(heroMin)}</div>
    </div>
    <div class="shrink-0 font-disp text-[20px] font-semibold leading-none tracking-[-.02em] tabular-nums">${heroPct}</div>
  </div>`;
  const rest = rows.slice(1);
  if (!rest.length) return hero;
  const maxRest = Math.max(1, ...rest.map(r => r[1]));
  const tiles = rest.map(([n, m], i) => {
    const pct = fmtPct(total ? m / total * 100 : 0);
    const fill = ED_GREYS[(i + 1) % ED_GREYS.length] || '#5A5A5A';
    const bw = Math.max(3, (m / maxRest) * 100).toFixed(1);
    return `<div class="flex items-center gap-2.5 py-[6px] [&:not(:first-child)]:border-t [&:not(:first-child)]:border-[#1F1F1F]" tabindex="0" data-tip="${esc(n + ': ' + fmtMin(m) + ', ' + pct)}">
      <span class="min-w-0 flex-1 truncate text-[12px] font-medium text-white">${esc(n)}</span>
      <span class="hidden relative h-[6px] w-16 shrink-0 overflow-hidden rounded-full bg-[#1C1C1C] sm:block"><span class="absolute inset-y-0 left-0 rounded-full" style="width:${bw}%;background:${fill === '#2E2E2E' ? '#5A5A5A' : fill}"></span></span>
      <span class="shrink-0 whitespace-nowrap text-right text-[11.5px] font-semibold tabular-nums text-white">${fmtMin(m)}</span>
    </div>`;
  }).join('');
  return `<div class="flex flex-col gap-2.5">${hero}<div>${tiles}</div></div>`;
}

/* Labels card: responsive non-overlapping monochrome hero + ranked list. */
export function labelsMapSvg(rows,total){
  if(!rows||!rows.length)return `<div class="flex h-[118px] items-center justify-center rounded-[10px] border border-dashed border-[#2E2E2E] text-xs text-[#9A9A9A]">No labels in this period.</div>`;
  return treemapSvg(rows.map(([n, m]) => [n, m]), total);
}

/* Timeline */
const INTENSITY=["#1E1E1E","#3A3A3A","#6B6B6B","#A8A8A3","#FFFFFF"];
export function timelineHtml(days,events,todayISO){
  const ds=daysList(days, todayISO);
  const blocks=new Map();
  const dayTotal=new Map(), dayTop=new Map();
  for(const e of events){
    const day=e.startedAt.slice(0,10); const h=+e.startedAt.slice(11,13); const b=Math.floor(h/3);
    const k=day+"|"+b; blocks.set(k,(blocks.get(k)||0)+e.minutes);
    dayTotal.set(day,(dayTotal.get(day)||0)+e.minutes);
    if(!dayTop.has(day))dayTop.set(day,new Map());
    const t=dayTop.get(day); t.set(e.project,(t.get(e.project)||0)+e.minutes);
  }
  let maxBlock=1; for(const v of blocks.values())maxBlock=Math.max(maxBlock,v);
  const cell=(day,b)=>{
    const v=blocks.get(day+"|"+b)||0;
    const lvl=v===0?0:Math.min(4,Math.ceil(v/maxBlock*5)-0===0?0:Math.max(1,Math.min(4,Math.ceil(v/maxBlock*4))));
    const dLabel=new Date(day+"T12:00:00Z").toLocaleDateString("en-GB",{day:"numeric",month:"short",year:"numeric",timeZone:"UTC"});
    const top=[...(dayTop.get(day)||new Map()).entries()].sort((a,b)=>b[1]-a[1])[0];
    const blurb=`${dLabel}, ${String(b*3).padStart(2,"0")}–${String((b+1)*3).padStart(2,"0")}: ${fmtMin(v)} in block · day total ${fmtMin(dayTotal.get(day)||0)}${top?` · top project ${top[0]}`:""}`;
    return `<button type="button" class="mcell aspect-square w-full justify-self-start rounded-[2px] border-0 p-0" style="background:${INTENSITY[lvl]}" data-tip="${esc(blurb)}" aria-label="${esc(blurb)}" tabindex="0"></button>`;
  };
  let html=`<div class="mb-[10px] mt-0 flex items-center gap-[5px] text-xs text-[#9A9A9A]"><span>Less</span>${INTENSITY.map(c=>`<i class="inline-block h-2.5 w-2.5 rounded-[2px]" style="background:${c}" aria-hidden="true"></i>`).join("")}<span>More</span></div>`;
  const cellMax=days<=7?20:days<=14?22:24;
  html+=`<div class="grid gap-[3px]" style="grid-template-columns:repeat(${ds.length},1fr);--cellmax:${cellMax}px" role="presentation">`;
  for(let b=0;b<8;b++)for(const day of ds)html+=cell(day,b);
  html+="</div>";
  html+=`<div class="mt-[10px] flex items-center justify-between font-mono text-[10px] uppercase tracking-[.04em] text-[#9A9A9A]" aria-hidden="true"><span>${ds[0].slice(5).replace("-","/")}</span><span>${ds[ds.length-1].slice(5).replace("-","/")}</span></div>`;
  return {html, ds, dayTotal, dayTop};
}
export function daysList(days, endISO){
  const out=[];
  const [y,m,d]=endISO.split("-").map(Number);
  const endMs=Date.UTC(y,m-1,d);
  for(let i=days-1;i>=0;i--){const x=new Date(endMs-i*86400000);out.push(`${x.getUTCFullYear()}-${String(x.getUTCMonth()+1).padStart(2,"0")}-${String(x.getUTCDate()).padStart(2,"0")}`);}
  return out;
}

/* Hourly */
export function hourlySvg(events){
  const byHour=Array.from({length:24},()=>0); const byLang=Array.from({length:24},()=>new Map());
  for(const e of events){const h=+e.startedAt.slice(11,13);byHour[h]+=e.minutes;const m=byLang[h];m.set(e.language,(m.get(e.language)||0)+e.minutes);}
  const max=Math.max(1,...byHour); const peakH=byHour.indexOf(max);
  const W=960,H=300,padL=52,padB=34,padT=34,padR=12;
  const iw=W-padL-padR, ih=H-padT-padB;
  const colW=iw/24; let sq=colW*0.55; const pitchY=ih/16;
  const rowsN=16;
  sq=Math.min(sq,pitchY-2.2);
  const unit=max/rowsN;
  const baseY=padT+ih;
  const gridSq=[];
  for(let h=0;h<24;h++){
    const cx=padL+colW*h+colW/2;
    for(let r=0;r<rowsN;r++){
      gridSq.push(`<rect x="${(cx-sq/2).toFixed(1)}" y="${(baseY-(r+1)*pitchY+1.3).toFixed(1)}" width="${sq.toFixed(1)}" height="${sq.toFixed(1)}" rx="1.5" fill="#2A2A2A"/>`);
    }
  }
  const stacks=byHour.map((v,h)=>{
    const cx=padL+colW*h+colW/2, n=v>0?Math.max(1,Math.round(v/unit)):0;
    const top=[...byLang[h].entries()].sort((a,b)=>b[1]-a[1])[0];
    const topN=top?Math.round(top[1]/unit):0;
    let s="";
    for(let r=0;r<n;r++){
      const isTop=r>=n-topN;
      s+=`<rect x="${(cx-sq/2).toFixed(1)}" y="${(baseY-(r+1)*pitchY+1.3).toFixed(1)}" width="${sq.toFixed(1)}" height="${sq.toFixed(1)}" rx="1.5" fill="${isTop?"#171715":"#B9B7B1"}"/>`;
    }
    return s;
  }).join("");
  const gridY=[0,0.33,0.66,1].map(f=>{
    const y=padT+ih*(1-f);
    return `<line x1="${padL}" x2="${W-padR}" y1="${y.toFixed(1)}" y2="${y.toFixed(1)}" stroke="#2A2A2A" stroke-width="1" stroke-dasharray="1 4" stroke-linecap="round"/><text x="${padL-8}" y="${(y+3.5).toFixed(1)}" text-anchor="end" font-size="10" fill="#9A9A9A" font-family="Geist Mono">${fmtMin(Math.round(max*f))}</text>`;
  }).join("");
  const px=padL+colW*peakH+colW/2, py=padT+ih-Math.round(max/unit)*pitchY;
  const hlabels=byHour.map((_,h)=>`<text x="${(padL+colW*h+colW/2).toFixed(1)}" y="${H-10}" text-anchor="middle" font-size="9.5" fill="#9A9A9A" font-family="Geist Mono">${String(h).padStart(2,"0")}</text>`).join("");
  const hots=byHour.map((v,h)=>{
    const top=[...byLang[h].entries()].sort((a,b)=>b[1]-a[1])[0];
    const range=`${String(h).padStart(2,"0")}:00–${String(h+1).padStart(2,"0")}:00`;
    const blurb=`${range} · ${fmtMin(v)}${top?` · top language ${top[0]}`:""}`;
    const x0=padL+colW*h;
    return `<rect class="hot" x="${x0.toFixed(1)}" y="${padT}" width="${colW.toFixed(1)}" height="${ih}" fill="transparent" tabindex="0" data-tip="${esc(blurb)}" aria-label="${esc(blurb)}" role="button"/>`;
  }).join("");
  const legend=`<g font-size="11" fill="#9A9A9A" font-family="Inter"><rect x="${padL+70}" y="${padT-22}" width="9" height="9" rx="2" fill="#2E2E2E"/><text x="${padL+84}" y="${padT-14}">Other languages</text><rect x="${padL+196}" y="${padT-22}" width="9" height="9" rx="2" fill="#FFFFFF"/><text x="${padL+210}" y="${padT-14}">Top language</text></g>`;
  return {svg:`<svg class="block h-auto w-full" viewBox="0 0 ${W} ${H}" role="presentation" aria-hidden="true">
    ${gridY}${legend}${gridSq.join("")}${stacks}
    <circle cx="${px.toFixed(1)}" cy="${Math.max(padT-4,py).toFixed(1)}" r="3.5" fill="#FFFFFF"/>
    <text x="${Math.min(W-52,Math.max(padL+24,px)).toFixed(1)}" y="${Math.max(12,py-12).toFixed(1)}" text-anchor="middle" font-size="10.5" font-weight="600" fill="#FFFFFF" font-family="Geist Mono">${String(peakH).padStart(2,"0")}:00 · ${fmtMin(max)}</text>
    ${hlabels}${hots}</svg>`, peakH, byHour};
}
