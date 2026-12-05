(() => { const v = globalThis.__mmViewer, out = []; v.scene.traverse((o) => { if (!o.isMesh || !/planes/i.test(o.name + (o.parent?.name || ''))) return;
  const m = o.material, b = new (v.scene.position.constructor)(), box = o.geometry.boundingBox || (o.geometry.computeBoundingBox(), o.geometry.boundingBox);
  const ws = new (v.scene.position.constructor)(); o.getWorldScale(ws);
  out.push({ name: o.name, visible: o.visible, parentVisible: o.parent?.visible, mat: m?.type, blending: m?.blending, opacity: m?.opacity, transparent: m?.transparent, depthWrite: m?.depthWrite, color: m?.color?.getHexString?.(), uniforms: m?.uniforms ? Object.keys(m.uniforms).slice(0, 30) : null, size: box.max.clone().sub(box.min).toArray().map(x => +x.toFixed(2)), worldScale: ws.toArray().map(x => +x.toFixed(4)), layers: o.layers.mask }); });
  return out; })()
