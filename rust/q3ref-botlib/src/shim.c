/* The engine functions the C botlib and q3shared call, for the test binary:
   Com_Printf goes to the same log as the botlib's prints. All weak: a test
   binary that also links the engine's (q3ref's shim, for qcommon's
   collision map) uses those.

   Part of the GPL Quake III Arena source port, GPLv2 or later. */
#include "q_shared.h"

void bt_out_append( const char *s, int n );

__attribute__((weak)) void Com_Memset( void *dest, const int val, const size_t count ) {
	memset( dest, val, count );
}

__attribute__((weak)) void Com_Memcpy( void *dest, const void *src, const size_t count ) {
	memcpy( dest, src, count );
}

__attribute__((weak)) void QDECL Com_Printf( const char *fmt, ... ) {
	char buf[4096];
	va_list ap;
	int n;

	va_start( ap, fmt );
	n = vsnprintf( buf, sizeof( buf ), fmt, ap );
	va_end( ap );
	if ( n > (int)sizeof( buf ) - 1 ) {
		n = sizeof( buf ) - 1;
	}
	bt_out_append( buf, n );
}

__attribute__((weak)) void QDECL Com_Error( int level, const char *fmt, ... ) {
	va_list ap;

	va_start( ap, fmt );
	fprintf( stderr, "Com_Error %d: ", level );
	vfprintf( stderr, fmt, ap );
	fprintf( stderr, "\n" );
	va_end( ap );
	abort();
}

/* What the Rust code calls (q3shared's com_printf! and com_error!, which
   format at the call site): the same, the message formatted. */
__attribute__((weak)) void Com_PrintString( const char *msg ) {
	Com_Printf( "%s", msg );
}

__attribute__((weak)) void Com_ErrorString( int level, const char *msg ) {
	Com_Error( level, "%s", msg );
}
