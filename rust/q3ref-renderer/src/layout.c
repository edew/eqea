/* sizeof and the offsets of some fields of the renderer's structs, as the
   C compiler lays them out, for the layout test against q3renderer::types.

   Part of the GPL Quake III Arena source port, GPLv2 or later. */
#include <stddef.h>
#include "tr_local.h"

typedef struct {
	const char *name;
	size_t value;
} test_layout_t;

#define S( t ) { "sizeof " #t, sizeof( t ) },
#define O( t, f ) { "offsetof " #t " " #f, offsetof( t, f ) },

const test_layout_t test_layout[] = {
	S( trGlobals_t ) S( backEndState_t ) S( shaderCommands_t ) S( shader_t ) S( shaderStage_t )
	S( image_t ) S( model_t ) S( world_t ) S( msurface_t ) S( mnode_t ) S( refdef_t ) S( refEntity_t )
	S( trRefEntity_t ) S( trRefdef_t ) S( viewParms_t ) S( glconfig_t ) S( glstate_t ) S( refimport_t )
	S( refexport_t ) S( backEndData_t ) S( drawSurf_t ) S( srfSurfaceFace_t ) S( srfGridMesh_t )
	S( srfTriangles_t ) S( fog_t ) S( dlight_t ) S( polyVert_t ) S( srfPoly_t ) S( fontInfo_t )
	S( markFragment_t ) S( orientation_t ) S( skin_t ) S( cvar_t ) S( renderCommandList_t )
	O( trGlobals_t, world ) O( trGlobals_t, refdef ) O( trGlobals_t, viewParms ) O( trGlobals_t, shaders )
	O( trGlobals_t, sinTable ) O( trGlobals_t, fogTable ) O( backEndState_t, refdef ) O( backEndState_t, viewParms )
	O( shaderCommands_t, xyz ) O( shaderCommands_t, svars ) O( shaderCommands_t, shader ) O( shaderCommands_t, xstages )
	O( backEndData_t, commands ) O( backEndData_t, polys )
	{ NULL, 0 }
};
