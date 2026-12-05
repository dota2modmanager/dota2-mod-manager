(() => { const m = globalThis.__mmMap, k = 0.0254, S = (x, y, z) => [y * k, z * k, x * k];
  const c = JSON.parse(globalThis.__mmCam || '{"pos":[0,-600,1039.23],"at":[0,0,0],"vfov":59.86}');
  m.camera.position.set(...S(...c.pos)); m.controls.target.set(...S(...c.at)); m.camera.fov = c.vfov; m.camera.near = 0.5; m.camera.far = 3300 * k * 3; m.camera.updateProjectionMatrix(); m.controls.update();
  return { pos: m.camera.position.toArray(), aspect: m.camera.aspect }; })()
