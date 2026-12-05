import bpy, addon_utils
for m in ("SourceIO", "blender_mcp_addon"):
    try:
        addon_utils.enable(m, default_set=True, persistent=True)
        print("ENABLED", m, addon_utils.check(m))
    except Exception as e:
        print("FAIL", m, e)
bpy.ops.wm.save_userpref()
