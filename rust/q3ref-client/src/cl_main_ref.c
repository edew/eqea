/* cl_main.c as the oracle builds it (renamed by rename.h), with accessors for
   its static state that the comparison tests read and set. */
#include "cl_main.c"

/* CL_Record_f's static name buffer */
char *ref_cl_main_demoName( void ) {
	return demoName;
}

/* the static helpers */
void ref_CL_WalkDemoExt( char *arg, char *name, int *demofile ) {
	CL_WalkDemoExt( arg, name, demofile );
}

void ref_CL_SetServerInfo( serverInfo_t *server, const char *info, int ping ) {
	CL_SetServerInfo( server, info, ping );
}

void ref_CL_SetServerInfoByAddress( netadr_t from, const char *info, int ping ) {
	CL_SetServerInfoByAddress( from, info, ping );
}
