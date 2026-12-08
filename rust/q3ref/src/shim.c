/* What the reference files need from the rest of the engine. */
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "q_shared.h"
#include "qcommon.h"

void Com_Memset( void *dest, const int val, const size_t count ) {
	memset( dest, val, count );
}

void Com_Memcpy( void *dest, const void *src, const size_t count ) {
	memcpy( dest, src, count );
}

size_t ref_sizeof_huffman_t( void ) {
	return sizeof( huffman_t );
}

size_t ref_sizeof_node_t( void ) {
	return sizeof( node_t );
}

/* Shared by the C reference and the Rust port in a test binary; neither is
   renamed. Tests keep both off the error paths, so Com_Error aborts. */
/* msg.c dereferences it unchecked; integer 0 prints nothing */
static cvar_t shownet;
cvar_t *cl_shownet = &shownet;

void QDECL Com_Printf( const char *fmt, ... ) {
	va_list ap;
	va_start( ap, fmt );
	vprintf( fmt, ap );
	va_end( ap );
}

void QDECL Com_Error( int level, const char *fmt, ... ) {
	va_list ap;
	va_start( ap, fmt );
	vfprintf( stderr, fmt, ap );
	va_end( ap );
	abort();
}

/* q_shared.c's, for msg.c */
void Q_strncpyz( char *dest, const char *src, int destsize ) {
	if ( !dest || !src || destsize < 1 ) {
		Com_Error( ERR_FATAL, "Q_strncpyz: bad arguments" );
	}
	strncpy( dest, src, destsize - 1 );
	dest[destsize - 1] = 0;
}
