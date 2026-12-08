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

/* The zone, zero-filled as Z_Malloc's is */
void *Z_Malloc( int size ) {
	return calloc( 1, size );
}

/* Small allocations, as plain malloc */
void *S_Malloc( int size ) {
	return malloc( size );
}

/* The files exec can read */
static const char *files[][2] = {
	{ "a.cfg", "echo from a; set fa 1\n" },
	{ "nested.cfg", "exec a\necho nested done\n" },
	{ "wait.cfg", "echo w1; wait; echo w2\n" },
	{ "quotes.cfg", "echo \"a;b\" c;echo d // e\n/* f */ echo g" },
	{ "long.cfg", "echo LONG_LINE_PLACEHOLDER\n" },
};

int FS_ReadFile( const char *qpath, void **buffer ) {
	int i;
	for ( i = 0; i < (int)( sizeof( files ) / sizeof( files[0] ) ); i++ ) {
		if ( !strcmp( qpath, files[i][0] ) ) {
			const char *text = files[i][1];
			char *copy;
			int len;
			if ( !strcmp( qpath, "long.cfg" ) ) {
				/* a line longer than MAX_CMD_LINE */
				static char longtext[1600];
				memset( longtext, 'x', sizeof( longtext ) );
				memcpy( longtext, "echo ", 5 );
				memcpy( longtext + 1500, "\necho after\n", 13 );
				longtext[1513] = 0;
				text = longtext;
			}
			len = strlen( text );
			copy = malloc( len + 1 );
			memcpy( copy, text, len + 1 );
			*buffer = copy;
			return len;
		}
	}
	*buffer = NULL;
	return -1;
}

void FS_FreeFile( void *buffer ) {
	free( buffer );
}

/* The game modules' commands and the server connection: they print, and
   take nothing */
static cvar_t cl_running, sv_running;
cvar_t *com_cl_running = &cl_running;
cvar_t *com_sv_running = &sv_running;

void ref_shim_set_running( int cl, int sv ) {
	cl_running.integer = cl;
	sv_running.integer = sv;
}

qboolean CL_GameCommand( void ) {
	Com_Printf( "[cl_game]\n" );
	return qfalse;
}

qboolean SV_GameCommand( void ) {
	Com_Printf( "[sv_game]\n" );
	return qfalse;
}

qboolean UI_GameCommand( void ) {
	Com_Printf( "[ui]\n" );
	return qfalse;
}

void CL_ForwardCommandToServer( const char *string ) {
	Com_Printf( "[forward %s]\n", string );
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
