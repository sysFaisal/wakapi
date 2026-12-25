/* Deterministic seeded SAMPLE_DATA (~1,200 events) — ported verbatim from
   wakapife/dashboard/app.js. Anchor "today": 20 Dec 2026, Asia/Jakarta (WIB).
   Used as the fallback source when the backend has no data for the user,
   so the dashboard renders identically in demo mode. */

export const ANCHOR = "2026-12-20"; // WIB today (sample anchor)
export const PROJECTS = ["atlas-api","nova-web","orbit-mobile","pulse-cli","docs-site","infra-core"];
export const LANGUAGES = ["TypeScript","Python","Go","Rust","CSS"];
export const EDITORS = ["VS Code","Neovim","JetBrains","Zed"];
export const OSES = ["macOS","Linux","Windows"];
export const LABELS = ["frontend","backend","infra","urgent","docs","tech-debt"];
export const CATEGORIES = ["Product work","Bug fixes","Code review","Testing","Maintenance"];

/* mulberry32 — tiny deterministic PRNG */
function mulberry32(seed){let a=seed>>>0;return function(){a|=0;a=a+0x6D2B79F5|0;let t=Math.imul(a^a>>>15,1|a);t=t+Math.imul(t^t>>>7,61|t)^t;return((t^t>>>14)>>>0)/4294967296;}}
const rand = mulberry32(20261220);
function pick(r,weights){let x=r(),s=0;for(let i=0;i<weights.length;i++){s+=weights[i];if(x<s)return i;}return weights.length-1;}

function buildData(){
  const out=[]; let id=0;
  const [ay,am,ad]=ANCHOR.split("-").map(Number);
  const anchorMs=Date.UTC(ay,am-1,ad);
  const hourW=[0.2,0.1,0.1,0.1,0.2,0.4,0.8,1.6,3.2,5.2,6.0,6.0,3.4,3.8,6.0,6.0,5.6,5.2,3.0,1.8,1.4,1.0,0.6,0.3];
  const hwSum=hourW.reduce((a,b)=>a+b,0);
  const hourCum=[]; {let s=0;for(const w of hourW){s+=w/hwSum;hourCum.push(s);}}
  for(let ago=89;ago>=0;ago--){
    const d=new Date(anchorMs-ago*86400000);
    const y=d.getUTCFullYear(), m=d.getUTCMonth()+1, dd=d.getUTCDate(), wd=d.getUTCDay();
    const weekend=(wd===0||wd===6);
    const nEvents=weekend?Math.round(3+rand()*4):Math.round(14+rand()*7);
    for(let k=0;k<nEvents;k++){
      const r=rand();
      let h=0; for(let i=0;i<24;i++){if(r<=hourCum[i]){h=i;break;}}
      const proj=PROJECTS[pick(rand,[.30,.26,.15,.11,.08,.10])];
      const langW = proj==="atlas-api"?[.28,.42,.20,.08,.02] : proj==="nova-web"?[.62,.12,.06,.04,.16] : proj==="orbit-mobile"?[.50,.18,.14,.06,.12] : proj==="pulse-cli"?[.18,.30,.26,.22,.04] : proj==="docs-site"?[.36,.24,.08,.04,.28] : [.22,.30,.24,.18,.06];
      const lang=LANGUAGES[pick(rand,langW)];
      const editor=EDITORS[pick(rand,[.42,.30,.20,.08])];
      const os=OSES[pick(rand,[.48,.36,.16])];
      const label=LABELS[pick(rand,[.16,.34,.17,.09,.10,.14])];
      const cat=CATEGORIES[pick(rand,[.36,.20,.18,.14,.12])];
      const minute=Math.floor(rand()*60);
      const ts=new Date(Date.UTC(y,m-1,dd,h,minute));
      const startedAt=ts.toISOString();
      const minutes=8+Math.floor(rand()*52); // 8–59 min events
      out.push({id:++id,startedAt,minutes,project:proj,language:lang,editor,os,label,category:cat});
    }
  }
  return out;
}
export const SAMPLE_DATA=buildData();
