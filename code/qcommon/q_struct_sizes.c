/*
===========================================================================
Copyright (C) 1999-2005 Id Software, Inc.

This file is part of Quake III Arena source code.

Quake III Arena source code is free software; you can redistribute it
and/or modify it under the terms of the GNU General Public License as
published by the Free Software Foundation; either version 2 of the License,
or (at your option) any later version.

Quake III Arena source code is distributed in the hope that it will be
useful, but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
GNU General Public License for more details.

You should have received a copy of the GNU General Public License
along with Quake III Arena source code; if not, write to the Free Software
Foundation, Inc., 51 Franklin St, Fifth Floor, Boston, MA  02110-1301  USA
===========================================================================
*/
// q_struct_sizes.c -- compile-time checks that structs read from files,
// sent over the network or shared with 32-bit QVMs have the sizes they had
// in the original 32-bit build, on every architecture. Nothing here runs.

#include "../game/q_shared.h"
#include "qfiles.h"
#include "../botlib/aasfile.h"
#include "../cgame/tr_types.h"
#include "../cgame/cg_public.h"
#include "../game/g_public.h"
#include "../game/botlib.h"
#include "../game/be_aas.h"
#include "../game/be_ai_goal.h"
#include "../game/be_ai_move.h"
#include "../game/be_ai_chat.h"
#include "../game/be_ai_weap.h"
#include "../ui/ui_public.h"

// C89 has no static_assert: a negative array size fails to compile.
#define Q_STATIC_ASSERT( cond, name ) typedef char q_static_assert_##name[ ( cond ) ? 1 : -1 ]
#define ASSERT_SIZE( type, size ) Q_STATIC_ASSERT( sizeof( type ) == ( size ), type )

// BSP files (qfiles.h)
ASSERT_SIZE( lump_t, 8 );
ASSERT_SIZE( dheader_t, 144 );
ASSERT_SIZE( dmodel_t, 40 );
ASSERT_SIZE( dshader_t, 72 );
ASSERT_SIZE( dplane_t, 16 );
ASSERT_SIZE( dnode_t, 36 );
ASSERT_SIZE( dleaf_t, 48 );
ASSERT_SIZE( dbrushside_t, 8 );
ASSERT_SIZE( dbrush_t, 12 );
ASSERT_SIZE( dfog_t, 72 );
ASSERT_SIZE( drawVert_t, 44 );
ASSERT_SIZE( dsurface_t, 104 );

// MD3 and MD4 models (qfiles.h)
ASSERT_SIZE( md3Frame_t, 56 );
ASSERT_SIZE( md3Tag_t, 112 );
ASSERT_SIZE( md3Surface_t, 108 );
ASSERT_SIZE( md3Shader_t, 68 );
ASSERT_SIZE( md3Triangle_t, 12 );
ASSERT_SIZE( md3St_t, 8 );
ASSERT_SIZE( md3XyzNormal_t, 8 );
ASSERT_SIZE( md3Header_t, 108 );
ASSERT_SIZE( md4Weight_t, 20 );
ASSERT_SIZE( md4Vertex_t, 44 );
ASSERT_SIZE( md4Triangle_t, 12 );
ASSERT_SIZE( md4Surface_t, 168 );
ASSERT_SIZE( md4Bone_t, 48 );
ASSERT_SIZE( md4Frame_t, 88 );
ASSERT_SIZE( md4LOD_t, 12 );
ASSERT_SIZE( md4Header_t, 100 );

// QVM files (qfiles.h)
ASSERT_SIZE( vmHeader_t, 32 );

// AAS files (aasfile.h)
ASSERT_SIZE( aas_lump_t, 8 );
ASSERT_SIZE( aas_header_t, 124 );
ASSERT_SIZE( aas_bbox_t, 32 );
ASSERT_SIZE( aas_reachability_t, 44 );
ASSERT_SIZE( aas_areasettings_t, 28 );
ASSERT_SIZE( aas_portal_t, 20 );
ASSERT_SIZE( aas_cluster_t, 16 );
ASSERT_SIZE( aas_plane_t, 20 );
ASSERT_SIZE( aas_edge_t, 8 );
ASSERT_SIZE( aas_face_t, 24 );
ASSERT_SIZE( aas_area_t, 48 );
ASSERT_SIZE( aas_node_t, 12 );

// Network and demos (q_shared.h)
ASSERT_SIZE( entityState_t, 208 );
ASSERT_SIZE( playerState_t, 468 );
ASSERT_SIZE( usercmd_t, 24 );
ASSERT_SIZE( gameState_t, 20100 );

// Shared with game modules through the syscall interface
ASSERT_SIZE( vmCvar_t, 272 );
ASSERT_SIZE( cplane_t, 20 );
ASSERT_SIZE( trace_t, 56 );
ASSERT_SIZE( markFragment_t, 8 );
ASSERT_SIZE( orientation_t, 48 );
ASSERT_SIZE( glyphInfo_t, 80 );
ASSERT_SIZE( fontInfo_t, 20548 );
ASSERT_SIZE( qtime_t, 36 );
ASSERT_SIZE( entityShared_t, 308 );
ASSERT_SIZE( sharedEntity_t, 516 );
ASSERT_SIZE( snapshot_t, 53772 );
ASSERT_SIZE( polyVert_t, 24 );
ASSERT_SIZE( refEntity_t, 140 );
ASSERT_SIZE( refdef_t, 368 );
ASSERT_SIZE( glconfig_t, 11332 );
ASSERT_SIZE( uiClientState_t, 3084 );
ASSERT_SIZE( bot_input_t, 40 );
ASSERT_SIZE( bsp_trace_t, 84 );
ASSERT_SIZE( bot_entitystate_t, 112 );
ASSERT_SIZE( aas_entityinfo_t, 140 );
ASSERT_SIZE( aas_areainfo_t, 52 );
ASSERT_SIZE( aas_clientmove_t, 84 );
ASSERT_SIZE( aas_altroutegoal_t, 24 );
ASSERT_SIZE( aas_predictroute_t, 36 );
ASSERT_SIZE( bot_goal_t, 56 );
ASSERT_SIZE( bot_initmove_t, 68 );
ASSERT_SIZE( bot_moveresult_t, 52 );
ASSERT_SIZE( bot_avoidspot_t, 20 );
ASSERT_SIZE( bot_match_t, 328 );
ASSERT_SIZE( weaponinfo_t, 552 );

// bot_consolemessage_t ends with list pointers the engine keeps to itself
// (see BotNextConsoleMessage); the fields copied to the game module must
// sit where a 32-bit QVM has them.
Q_STATIC_ASSERT( offsetof( bot_consolemessage_t, message ) == 12, bot_consolemessage_message );
