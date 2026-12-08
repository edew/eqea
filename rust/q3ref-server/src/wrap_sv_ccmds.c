/* sv_ccmds.c as built for the oracle, its static functions callable */
#include "server/sv_ccmds.c"

client_t *ref_w_SV_GetPlayerByName( void ) { return SV_GetPlayerByName(); }
client_t *ref_w_SV_GetPlayerByNum( void ) { return SV_GetPlayerByNum(); }

/* the operator commands SV_AddOperatorCommands registers, by name */
xcommand_t ref_w_ccmd( const char *name ) {
	static const struct {
		const char *name;
		xcommand_t f;
	} cmds[] = {
		{ "heartbeat", SV_Heartbeat_f }, { "kick", SV_Kick_f }, { "banUser", SV_Ban_f },
		{ "banClient", SV_BanNum_f }, { "clientkick", SV_KickNum_f }, { "status", SV_Status_f },
		{ "serverinfo", SV_Serverinfo_f }, { "systeminfo", SV_Systeminfo_f }, { "dumpuser", SV_DumpUser_f },
		{ "map_restart", SV_MapRestart_f }, { "sectorlist", SV_SectorList_f }, { "map", SV_Map_f },
		{ "devmap", SV_Map_f }, { "spmap", SV_Map_f }, { "spdevmap", SV_Map_f },
		{ "killserver", SV_KillServer_f }, { "say", SV_ConSay_f },
	};
	int i;
	for ( i = 0; i < sizeof( cmds ) / sizeof( cmds[0] ); i++ ) {
		if ( !strcmp( cmds[i].name, name ) ) {
			return cmds[i].f;
		}
	}
	return NULL;
}
