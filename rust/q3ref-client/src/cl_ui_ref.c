/* cl_ui.c as the oracle builds it (renamed by rename.h), with accessors for
   its static state that the comparison tests read and set. */
#include "cl_ui.c"

/* the static helpers, for calling directly from the tests */
void ref_cl_ui_GetClientState( uiClientState_t *state ) {
	GetClientState( state );
}
void ref_cl_ui_LAN_ResetPings( int source ) {
	LAN_ResetPings( source );
}
int ref_cl_ui_LAN_AddServer( int source, const char *name, const char *address ) {
	return LAN_AddServer( source, name, address );
}
void ref_cl_ui_LAN_RemoveServer( int source, const char *addr ) {
	LAN_RemoveServer( source, addr );
}
int ref_cl_ui_LAN_GetServerCount( int source ) {
	return LAN_GetServerCount( source );
}
void ref_cl_ui_LAN_GetServerAddressString( int source, int n, char *buf, int buflen ) {
	LAN_GetServerAddressString( source, n, buf, buflen );
}
void ref_cl_ui_LAN_GetServerInfo( int source, int n, char *buf, int buflen ) {
	LAN_GetServerInfo( source, n, buf, buflen );
}
int ref_cl_ui_LAN_GetServerPing( int source, int n ) {
	return LAN_GetServerPing( source, n );
}
serverInfo_t *ref_cl_ui_LAN_GetServerPtr( int source, int n ) {
	return LAN_GetServerPtr( source, n );
}
int ref_cl_ui_LAN_CompareServers( int source, int sortKey, int sortDir, int s1, int s2 ) {
	return LAN_CompareServers( source, sortKey, sortDir, s1, s2 );
}
void ref_cl_ui_LAN_MarkServerVisible( int source, int n, qboolean visible ) {
	LAN_MarkServerVisible( source, n, visible );
}
int ref_cl_ui_LAN_ServerIsVisible( int source, int n ) {
	return LAN_ServerIsVisible( source, n );
}
void ref_cl_ui_GetClipboardData( char *buf, int buflen ) {
	GetClipboardData( buf, buflen );
}
void ref_cl_ui_Key_KeynumToStringBuf( int keynum, char *buf, int buflen ) {
	Key_KeynumToStringBuf( keynum, buf, buflen );
}
void ref_cl_ui_Key_GetBindingBuf( int keynum, char *buf, int buflen ) {
	Key_GetBindingBuf( keynum, buf, buflen );
}
void ref_cl_ui_CLUI_GetCDKey( char *buf, int buflen ) {
	CLUI_GetCDKey( buf, buflen );
}
void ref_cl_ui_CLUI_SetCDKey( char *buf ) {
	CLUI_SetCDKey( buf );
}
int ref_cl_ui_GetConfigString( int index, char *buf, int size ) {
	return GetConfigString( index, buf, size );
}
int ref_cl_ui_FloatAsInt( float f ) {
	return FloatAsInt( f );
}
