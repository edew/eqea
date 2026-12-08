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

/* Console output goes to a buffer the tests read with ref_shim_take_output,
   so the C and the Rust can be compared on what they print. */
static char out[1 << 20];
static int outlen;

static void out_append( const char *fmt, va_list ap ) {
	int n = vsnprintf( out + outlen, sizeof( out ) - outlen, fmt, ap );
	if ( n > 0 ) {
		outlen += n;
		if ( outlen > (int)sizeof( out ) - 1 ) {
			outlen = sizeof( out ) - 1;
		}
	}
}

void QDECL Com_Printf( const char *fmt, ... ) {
	va_list ap;
	va_start( ap, fmt );
	out_append( fmt, ap );
	va_end( ap );
}

void QDECL Com_DPrintf( const char *fmt, ... ) {
	va_list ap;
	Com_Printf( "[dev] " );
	va_start( ap, fmt );
	out_append( fmt, ap );
	va_end( ap );
}

/* Copies what has been printed since the last call (NUL-terminated,
   truncated to size) and clears it; returns its length. */
int ref_shim_take_output( char *buf, int size ) {
	int n = outlen < size - 1 ? outlen : size - 1;
	memcpy( buf, out, n );
	buf[n] = 0;
	outlen = 0;
	return n;
}

void QDECL Com_Error( int level, const char *fmt, ... ) {
	va_list ap;
	va_start( ap, fmt );
	vfprintf( stderr, fmt, ap );
	va_end( ap );
	abort();
}

/* The zone, as plain malloc */
char *CopyString( const char *in ) {
	char *s = malloc( strlen( in ) + 1 );
	strcpy( s, in );
	return s;
}

void Z_Free( void *ptr ) {
	free( ptr );
}

/* The command line the tests set: argc strings packed one after another,
   as Cmd_TokenizeString leaves them. */
static char args[8192];
static char *argv[64];
static int argc;

void ref_shim_set_args( const char *packed, int len, int count ) {
	int i;
	char *p = args;
	memcpy( args, packed, len );
	args[len] = 0;
	for ( i = 0; i < count; i++ ) {
		argv[i] = p;
		p += strlen( p ) + 1;
	}
	argc = count;
}

int Cmd_Argc( void ) {
	return argc;
}

char *Cmd_Argv( int arg ) {
	if ( (unsigned)arg >= (unsigned)argc ) {
		return "";
	}
	return argv[arg];
}

void Cmd_AddCommand( const char *cmd_name, void ( *function )( void ) ) {
}

/* FS_Printf on any handle writes to the output buffer, marked */
void QDECL FS_Printf( fileHandle_t h, const char *fmt, ... ) {
	va_list ap;
	char buf[4096];
	va_start( ap, fmt );
	vsnprintf( buf, sizeof( buf ), fmt, ap );
	va_end( ap );
	Com_Printf( "[file %d] %s", h, buf );
}

/* common.c's filter; any rule will do, both sides share it */
int Com_Filter( char *filter, char *name, int casesensitive ) {
	return strstr( name, filter ) != NULL;
}
