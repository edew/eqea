/* sizeof each public botlib struct as the C compiler lays it out, so the
   tests can check q3botlib::types against the oracle's headers. */
#include "q_shared.h"
#include "botlib.h"
#include "be_aas.h"
#include "be_ai_char.h"
#include "be_ai_chat.h"
#include "be_ai_gen.h"
#include "be_ai_goal.h"
#include "be_ai_move.h"
#include "be_ai_weap.h"
#include "be_ea.h"
#include "l_script.h"
#include "l_precomp.h"
#include "l_struct.h"
#include "l_libvar.h"
#include "aasfile.h"
#include "be_aas_def.h"
#include "be_ai_weight.h"
#include "be_interface.h"

typedef struct { const char *name; size_t size; } bt_layout_t;
const bt_layout_t bt_layout[] = {
	{ "aas_altroutegoal_t", sizeof( aas_altroutegoal_t ) },
	{ "aas_areainfo_t", sizeof( aas_areainfo_t ) },
	{ "aas_areasettings_t", sizeof( aas_areasettings_t ) },
	{ "aas_area_t", sizeof( aas_area_t ) },
	{ "aas_bbox_t", sizeof( aas_bbox_t ) },
	{ "aas_clientmove_t", sizeof( aas_clientmove_t ) },
	{ "aas_cluster_t", sizeof( aas_cluster_t ) },
	{ "aas_edge_t", sizeof( aas_edge_t ) },
	{ "aas_entityinfo_t", sizeof( aas_entityinfo_t ) },
	{ "aas_entity_t", sizeof( aas_entity_t ) },
	{ "aas_export_t", sizeof( aas_export_t ) },
	{ "aas_face_t", sizeof( aas_face_t ) },
	{ "aas_header_t", sizeof( aas_header_t ) },
	{ "aas_link_t", sizeof( aas_link_t ) },
	{ "aas_node_t", sizeof( aas_node_t ) },
	{ "aas_plane_t", sizeof( aas_plane_t ) },
	{ "aas_portal_t", sizeof( aas_portal_t ) },
	{ "aas_predictroute_t", sizeof( aas_predictroute_t ) },
	{ "aas_reachabilityareas_t", sizeof( aas_reachabilityareas_t ) },
	{ "aas_reachability_t", sizeof( aas_reachability_t ) },
	{ "aas_reversedlink_t", sizeof( aas_reversedlink_t ) },
	{ "aas_reversedreachability_t", sizeof( aas_reversedreachability_t ) },
	{ "aas_routingcache_t", sizeof( aas_routingcache_t ) },
	{ "aas_routingupdate_t", sizeof( aas_routingupdate_t ) },
	{ "aas_settings_t", sizeof( aas_settings_t ) },
	{ "aas_stringindex_t", sizeof( aas_stringindex_t ) },
	{ "aas_t", sizeof( aas_t ) },
	{ "aas_trace_t", sizeof( aas_trace_t ) },
	{ "ai_export_t", sizeof( ai_export_t ) },
	{ "bot_avoidspot_t", sizeof( bot_avoidspot_t ) },
	{ "bot_consolemessage_t", sizeof( bot_consolemessage_t ) },
	{ "bot_entitystate_t", sizeof( bot_entitystate_t ) },
	{ "bot_goal_t", sizeof( bot_goal_t ) },
	{ "bot_initmove_t", sizeof( bot_initmove_t ) },
	{ "bot_input_t", sizeof( bot_input_t ) },
	{ "botlib_export_t", sizeof( botlib_export_t ) },
	{ "botlib_globals_t", sizeof( botlib_globals_t ) },
	{ "botlib_import_t", sizeof( botlib_import_t ) },
	{ "bot_match_t", sizeof( bot_match_t ) },
	{ "bot_matchvariable_t", sizeof( bot_matchvariable_t ) },
	{ "bot_moveresult_t", sizeof( bot_moveresult_t ) },
	{ "bsp_entdata_t", sizeof( bsp_entdata_t ) },
	{ "bsp_link_t", sizeof( bsp_link_t ) },
	{ "bsp_surface_t", sizeof( bsp_surface_t ) },
	{ "bsp_trace_t", sizeof( bsp_trace_t ) },
	{ "cplane_t", sizeof( cplane_t ) },
	{ "define_t", sizeof( define_t ) },
	{ "ea_export_t", sizeof( ea_export_t ) },
	{ "fielddef_t", sizeof( fielddef_t ) },
	{ "fuzzyseperator_t", sizeof( fuzzyseperator_t ) },
	{ "indent_t", sizeof( indent_t ) },
	{ "libvar_t", sizeof( libvar_t ) },
	{ "pc_token_t", sizeof( pc_token_t ) },
	{ "projectileinfo_t", sizeof( projectileinfo_t ) },
	{ "punctuation_t", sizeof( punctuation_t ) },
	{ "script_t", sizeof( script_t ) },
	{ "source_t", sizeof( source_t ) },
	{ "structdef_t", sizeof( structdef_t ) },
	{ "token_t", sizeof( token_t ) },
	{ "weaponinfo_t", sizeof( weaponinfo_t ) },
	{ "weightconfig_t", sizeof( weightconfig_t ) },
	{ "weight_t", sizeof( weight_t ) },
	{ 0, 0 }
};
