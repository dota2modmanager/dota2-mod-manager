/* The recolor editor uses the same dota-loadout renderer as the dressed hero. */
import { useEffect, useRef, useState } from 'react';
import { effectCarrier } from '../preview3d/loadout-source.ts';
import type { HeroScene } from '../preview3d/scene.ts';
import type { ParticleDef, LoadoutResources } from '../../api/preview3d.ts';
import { drawnBox } from '../preview3d/effect-frame.ts';

/** How long an effect plays before the stage checks whether it drew anything. */
const LOOK_MS = 1500;

/** Whether a captured frame drew nothing a person would see: the same test the effect cards use. */
async function darkFrame(url:string):Promise<boolean>{
  const img=new Image();img.src=url;await img.decode();
  const c=document.createElement('canvas');c.width=320;c.height=180;
  const g=c.getContext('2d',{willReadFrequently:true,alpha:false});if(!g)return false;
  g.drawImage(img,0,0,c.width,c.height);
  return !drawnBox(g.getImageData(0,0,c.width,c.height).data,c.width,c.height);
}

export function hasSprites(def:ParticleDef):boolean {
  const renderers=Array.isArray(def.tree.m_Renderers)?def.tree.m_Renderers:[];
  return renderers.some(r=>r&&typeof r==='object'&&!Array.isArray(r)&&/^C_OP_Render(Sprites|Trails|Ropes|Models|Blobs|Projected)$/.test(String(r._class)))||def.children.some(hasSprites);
}
export function EffectStage({path,defs,sprites,resources,play}:{path:string;defs:ParticleDef[];sprites:Record<string,Uint8Array>;resources?:LoadoutResources;play:number}){
  const host=useRef<HTMLDivElement>(null),scene=useRef<HeroScene|null>(null),latest=useRef(defs);
  const [error,setError]=useState(''),[issues,setIssues]=useState(0),[dark,setDark]=useState(false);latest.current=defs;
  const look=useRef(0);
  // a while after it starts, the effect either drew something or left the stage black: say so instead of a black box
  const lookLater=()=>{const turn=++look.current;setDark(false);window.setTimeout(()=>{const active=scene.current;if(!active||turn!==look.current)return;
    void darkFrame(active.capture()).then(d=>{if(turn===look.current)setDark(d);}).catch(()=>{});},LOOK_MS);};
  useEffect(()=>{
    if(!host.current)return;
    const container=host.current,controller=new AbortController();setError('');setIssues(0);
    void import('../preview3d/scene.ts').then(({mountScene})=>mountScene(container,effectCarrier(),[],{signal:controller.signal,isolated:true,label:L`Предпросмотр эффекта`,sprites,resources,
      particles:latest.current.map(def=>({part:-1,def})),onWarnings:w=>{if(!controller.signal.aborted)setIssues(w.length);},
    })).then(async active=>{if(controller.signal.aborted){active.dispose();return;}scene.current=active;await active.effects(latest.current.map(def=>({part:-1,def})));lookLater();}).catch(e=>{if(!controller.signal.aborted)setError(String(e));});
    return()=>{controller.abort();scene.current=null;look.current++;};
  },[path,sprites,resources]);
  useEffect(()=>{const active=scene.current;if(!active)return;void active.effects(defs.map(def=>({part:-1,def}))).then(lookLater).catch(e=>{if(e.name!=='AbortError')setError(String(e));});},[defs,play]);
  return <><div ref={host} className="fx-canvas" />
    {!error&&dark&&defs.some(hasSprites)&&<div className="fx-none" id="fxDark">{L`Здесь этот эффект почти не виден: просмотр пока рисует не всё. В игре он выглядит полностью.`}</div>}
    {error&&<div className="fx-preview-status" role="alert">{L`Не удалось открыть 3D`}: {error}</div>}
    {!error&&issues>0&&<div className="fx-preview-status">{L`Часть эффекта пока не поддерживается`}</div>}
  </>;
}
